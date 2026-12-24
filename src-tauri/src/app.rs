// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum
//! What lives as long as the program: preferences, the open archive, and the quiet work in the background.
use crate::engine::archive::{Added, Archive, today};
use crate::engine::reader::{self, Hub};
use crate::engine::watch::Watcher;
use crate::error::{AppError, Res};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::AppHandle;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    /// `light`, `dark` or empty for the system's choice.
    pub theme: String,
    pub archive: Option<String>,
    pub notify: Option<bool>,
    /// Start with the computer and stay in the system tray when the window is closed.
    pub background: bool,
}

pub struct App {
    pub hub: Arc<Hub>,
    pub data: PathBuf,
    pub handle: AppHandle,
    pub prefs: Mutex<Prefs>,
    /// Asks the long job that is running to stop.
    pub stop: AtomicBool,
    busy: Mutex<()>,
}

/// Development only: write down what would be opened or announced instead of doing it.
pub fn quiet() -> bool {
    cfg!(debug_assertions) && std::env::var_os("FILEWREN_QUIET").is_some()
}

fn slug(root: &Path) -> String {
    // Capitals make no difference to a folder on Windows and macOS. On Linux they do.
    let name = root.to_string_lossy();
    let name = if cfg!(target_os = "linux") { name.into_owned() } else { name.to_lowercase() };
    crate::core::intake::hash_bytes(name.as_bytes())[..16].to_string()
}

impl App {
    pub fn new(handle: AppHandle, data: PathBuf, hub: Arc<Hub>) -> App {
        let prefs: Prefs = std::fs::read(data.join("settings.json")).ok().and_then(|b| serde_json::from_slice(&b).map_err(|e| tracing::error!(%e, "settings.json")).ok()).unwrap_or_default();
        App { hub, data, handle, prefs: Mutex::new(prefs), stop: AtomicBool::new(false), busy: Mutex::new(()) }
    }

    pub fn prefs(&self) -> Prefs {
        self.prefs.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn change(&self, f: impl FnOnce(&mut Prefs)) -> Res<()> {
        let mut g = self.prefs.lock().unwrap_or_else(|e| e.into_inner());
        let mut p = g.clone();
        f(&mut p);
        crate::core::intake::write_atomic(&self.data.join("settings.json"), &serde_json::to_vec_pretty(&p)?)?;
        *g = p;
        Ok(())
    }

    pub fn open(&self, root: &Path) -> Res<()> {
        if !root.is_absolute() || root.parent().is_none() {
            return Err(AppError::new("folder", "The archive needs a folder of its own.", "Choose or create a folder such as Filewren among your documents."));
        }
        if root.starts_with(&self.data) {
            return Err(AppError::new("folder", "That folder belongs to Filewren itself.", "Choose a folder among your documents."));
        }
        let dir = self.data.join("archives").join(slug(root));
        std::fs::create_dir_all(&dir)?;
        let a = Archive::open(root, Some(&dir.join("catalogue.db")), false)?;
        self.change(|p| p.archive = Some(root.to_string_lossy().into()))?;
        self.hub.set_archive(Some(Arc::new(a)));
        Ok(())
    }

    /// Invented papers in a folder of their own, so trying things out never touches the real archive.
    pub fn open_sample(&self, papers: &Path, fresh: bool) -> Res<()> {
        let root = self.data.join("sample");
        if fresh && root.exists() {
            self.hub.set_archive(None);
            clear_readonly(&root);
            std::fs::remove_dir_all(&root)?;
        }
        let new = !root.join("catalogue.db").exists();
        std::fs::create_dir_all(&root)?;
        let a = Archive::open(&root.join("Sample archive"), Some(&root.join("catalogue.db")), true)?;
        if new {
            a.fill_sample(papers)?;
        }
        self.hub.set_archive(Some(Arc::new(a)));
        Ok(())
    }

    /// One long job at a time, and it can be stopped.
    pub fn job<T>(&self, f: impl FnOnce(&AtomicBool) -> Res<T>) -> Res<T> {
        let _g = self.busy.try_lock().map_err(|_| AppError::new("busy", "Filewren is still busy with the last job.", "Wait for it to finish, or stop it."))?;
        self.stop.store(false, Ordering::Relaxed);
        f(&self.stop)
    }

    pub fn progress(&self, what: &str, done: usize, total: usize, name: &str) {
        (self.hub.emit)("progress", json!({ "what": what, "done": done, "total": total, "name": name }));
    }

    /// Papers from senders the person trusts go straight to their drawers.
    fn file_trusted(&self, a: &Archive) -> Res<()> {
        let ids = a.file_trusted(self.hub.focus.load(Ordering::Relaxed))?;
        if !ids.is_empty() {
            self.hub.tell("docs");
            (self.hub.emit)("trusted", json!({ "ids": ids }));
        }
        Ok(())
    }

    fn announce(&self, a: &Archive) -> Res<()> {
        if a.sample || self.prefs().notify == Some(false) {
            return Ok(());
        }
        let due = a.due()?;
        let news = a.news()?;
        let Some(first) = due.first() else {
            if news > 0 {
                self.notify(&if news == 1 { "The lookout noticed something in your papers".to_string() } else { format!("The lookout noticed {news} things in your papers") });
            }
            return Ok(());
        };
        // The papers' contents stay out of the notification; it may show on a locked screen.
        let body = if due.len() == 1 { format!("{} on {}", first.kind, first.date) } else { format!("{} dates need attention, the first on {}", due.len(), first.date) };
        self.notify(&if news > 0 { format!("{body}. The lookout noticed something, too") } else { body });
        self.hub.tell("reminders");
        Ok(())
    }

    fn notify(&self, body: &str) {
        if quiet() {
            tracing::info!(body, "would notify");
            (self.hub.emit)("would-notify", json!(body));
            return;
        }
        use tauri_plugin_notification::NotificationExt;
        if let Err(e) = self.handle.notification().builder().title("Filewren").body(body).show() {
            tracing::warn!(%e, "notification");
        }
    }
}

fn clear_readonly(dir: &Path) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() { clear_readonly(&p) } else { crate::core::intake::release(&p) }
    }
}

/// Watched folders, searchable copies, the index file and reminders.
pub fn keep_house(app: Arc<App>) {
    let spawned = std::thread::Builder::new().name("house".into()).spawn(move || {
        let mut w = Watcher::default();
        let mut told: Option<(Instant, String)> = None;
        loop {
            std::thread::sleep(Duration::from_millis(2500));
            let Ok(a) = app.hub.archive() else { continue };
            match w.look(&a) {
                Ok(v) if !v.is_empty() => {
                    let n = v.iter().filter(|x| matches!(x, Added::New { .. })).count();
                    app.hub.nudge();
                    app.hub.tell("docs");
                    (app.hub.emit)("watched", json!({ "added": n, "results": v }));
                }
                Err(e) => tracing::warn!(%e, "watching"),
                _ => {}
            }
            if let Err(e) = app.file_trusted(&a) {
                tracing::warn!(%e, "trusted senders");
            }
            if a.dirty.load(Ordering::Relaxed)
                && a.counts().is_ok_and(|c| c[1] == 0)
                && let Err(e) = a.refresh_copies(&app.hub.renderer).and_then(|_| a.write_index())
            {
                tracing::warn!(%e, "index");
            }
            let t = today();
            if told.as_ref().is_none_or(|(at, d)| at.elapsed() > Duration::from_secs(1800) || *d != t) {
                told = Some((Instant::now(), t));
                if let Err(e) = app.announce(&a) {
                    tracing::warn!(%e, "reminders");
                }
            }
        }
    });
    if let Err(e) = spawned {
        tracing::error!(%e, "house thread");
    }
}

pub fn start_readers(hub: &Arc<Hub>) {
    // One per four cores, and never more than two: reading should not slow anything else down.
    let n = std::thread::available_parallelism().map(|n| n.get() / 4).unwrap_or(1).clamp(1, 2);
    reader::start(hub, n);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_of_an_older_version_still_open() {
        // Versions before 0.1.0 also kept a licence and the start of a trial here.
        let old = br#"{"theme":"dark","archive":"/papers","notify":false,"background":true,"licence":"FW1.x.y","trial_start":"2026-11-02","latest":20761}"#;
        let p: Prefs = serde_json::from_slice(old).unwrap();
        assert_eq!((p.theme.as_str(), p.archive.as_deref(), p.notify, p.background), ("dark", Some("/papers"), Some(false), true));
        assert!(!serde_json::to_string(&p).unwrap().contains("licence"));
    }
}
