// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum
//! Everything the interface can ask for. Each command runs off the main thread and checks what it is given.
use crate::app::{App, Prefs, quiet};
use crate::core::extract::KINDS;
use crate::core::pdf::{self, Sheet};
use crate::core::{ics, intake, names, retention};
use crate::engine::archive::{Added, Archive, Drawer, Filed, OWN, Origin, Slip, now, stem_of, today};
use crate::engine::bundles::Bundle;
use crate::engine::files::{Report, csv, money};
use crate::engine::guess::Rule;
use crate::core::letter::{self, Draft, Fill};
use crate::engine::lookout::{BankLine, Look};
use crate::engine::lists::{Detail, DocRow, Found, ReminderRow};
use crate::engine::ocr::{self, Language};
use crate::engine::reader::key;
use crate::engine::watch::Watched;
use crate::error::{AppError, Res};
use crate::platform::{ScanSettings, ScannerInfo, scanner};
use serde::Serialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use tauri::Manager;

macro_rules! commands {
    ($($(#[$m:meta])* fn $name:ident($s:ident $(, $a:ident: $t:ty)* $(,)?) -> $r:ty $body:block)*) => { $(
        $(#[$m])*
        #[tauri::command]
        #[allow(unused_braces)]
        pub async fn $name(app: tauri::State<'_, Arc<App>>, $($a: $t),*) -> Res<$r> {
            let $s = app.inner().clone();
            tauri::async_runtime::spawn_blocking(move || -> Res<$r> { $body }).await.map_err(AppError::internal)?
        }
    )* };
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Overview {
    version: &'static str,
    prefs: Shown,
    archive: Option<Place>,
    /// Suggested folder for a new archive.
    suggestion: String,
    held: i64,
    languages: Vec<Language>,
    kinds: &'static [&'static str],
    countries: Vec<(&'static str, &'static str)>,
    data: String,
    paused: bool,
    /// Started with the computer: stay out of sight until asked for.
    hidden: bool,
    letter_languages: &'static [(&'static str, &'static str)],
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Shown {
    theme: String,
    notify: bool,
    background: bool,
    own_archive: Option<String>,
}

#[derive(Serialize)]
pub struct Place {
    root: String,
    sample: bool,
    settings: HashMap<String, String>,
}

/// Settings of the archive that the interface may change.
const SETTINGS: &[&str] = &["languages", "country", "currency", "monthFirst", "copies", "mine", "view", "verified", "learn", "address"];

fn overview(s: &App) -> Res<Overview> {
    let p: Prefs = s.prefs();
    let a = s.hub.archive().ok();
    let docs = s.handle.path().document_dir().unwrap_or_else(|_| s.data.clone());
    #[cfg(debug_assertions)]
    let docs = std::env::var_os("FILEWREN_DATA_DIR").map(|d| PathBuf::from(d).with_extension("documents")).unwrap_or(docs);
    Ok(Overview {
        version: env!("CARGO_PKG_VERSION"),
        prefs: Shown { theme: p.theme, notify: p.notify != Some(false), background: p.background, own_archive: p.archive },
        held: a.as_ref().map(|a| a.count()).transpose()?.unwrap_or(0),
        archive: a.map(|a| -> Res<Place> { Ok(Place { root: a.root.to_string_lossy().into(), sample: a.sample, settings: a.settings()?.into_iter().filter(|(k, _)| SETTINGS.contains(&k.as_str())).collect() }) }).transpose()?,
        suggestion: docs.join("Filewren").to_string_lossy().into(),
        languages: ocr::languages(),
        kinds: KINDS,
        countries: retention::COUNTRIES.to_vec(),
        data: s.data.to_string_lossy().into(),
        paused: s.hub.paused.load(Ordering::Relaxed),
        hidden: std::env::args().any(|a| a == crate::BACKGROUND),
        letter_languages: letter::LANGUAGES,
    })
}

/// A place the person chose in a save dialog. Never inside the archive, where it would look like a document.
fn target(a: Option<&Archive>, path: &str, ext: &str) -> Res<PathBuf> {
    let mut p = PathBuf::from(path);
    if !p.is_absolute() || p.file_name().is_none() || !p.parent().is_some_and(Path::is_dir) {
        return Err(AppError::new("target", "That is not a place a file can be saved.", "Choose a folder that exists."));
    }
    if crate::engine::archive::ext_of(path) != ext {
        p = PathBuf::from(format!("{path}.{ext}"));
        if p.exists() {
            return Err(AppError::new("target", format!("“{}” already exists.", p.file_name().unwrap_or_default().to_string_lossy()), "Choose another name."));
        }
    }
    if a.is_some_and(|a| p.starts_with(&a.root)) {
        return Err(AppError::new("target", "Copies cannot be saved inside the archive folder.", "Choose a folder outside it, such as your desktop."));
    }
    Ok(p)
}

fn folder(a: &Archive, path: &str) -> Res<PathBuf> {
    let p = PathBuf::from(path);
    if !p.is_absolute() || !p.is_dir() {
        return Err(AppError::new("target", "That is not a folder.", "Choose a folder that exists."));
    }
    if p.starts_with(&a.root) {
        return Err(AppError::new("target", "Copies cannot be saved inside the archive folder.", "Choose a folder outside it, such as your desktop."));
    }
    Ok(p)
}

fn open_outside(s: &App, p: &Path, reveal: bool) -> Res<()> {
    if quiet() {
        tracing::info!(path = %p.display(), reveal, "would open");
        (s.hub.emit)("would-open", serde_json::json!(p.to_string_lossy()));
        return Ok(());
    }
    use tauri_plugin_opener::OpenerExt;
    let o = s.handle.opener();
    let r = if reveal { o.reveal_item_in_dir(p) } else { o.open_path(p.to_string_lossy(), None::<&str>) };
    r.map_err(|e| {
        tracing::warn!(%e, "open");
        AppError::new("open", "That could not be opened.", "Check that a program for this kind of file is installed.")
    })
}

/// Tell the window that something changed.
fn told<T>(s: &App, what: &str, r: Res<T>) -> Res<T> {
    s.hub.tell(what);
    r
}

impl App {
    fn forget_page(&self, a: &Archive, id: i64) {
        self.hub.renderer.forget(Some(key(a, id)));
    }
}

commands! {
    fn app_overview(s) -> Overview { overview(&s) }

    fn theme_set(s, theme: String) -> () {
        if !["", "light", "dark"].contains(&theme.as_str()) { return Err(AppError::internal("theme")); }
        s.change(|p| p.theme = theme)
    }
    fn notify_set(s, on: bool) -> () { s.change(|p| p.notify = Some(on)) }

    fn background_set(s, on: bool) -> () {
        if quiet() {
            (s.hub.emit)("would-autostart", serde_json::json!(on));
        } else {
            use tauri_plugin_autostart::ManagerExt;
            let auto = s.handle.autolaunch();
            // Switching off what is already off is an error to the system, but not to a person.
            let r = if on { auto.enable() } else if auto.is_enabled().unwrap_or(false) { auto.disable() } else { Ok(()) };
            r.map_err(|e| {
                tracing::warn!(%e, "autostart");
                AppError::new("autostart", "The system did not let Filewren start by itself.", "Look at the programs that start when you sign in, in your system settings. Nothing else was changed.")
            })?;
        }
        s.change(|p| p.background = on)
    }

    fn setting_set(s, key: String, value: String) -> () {
        if !SETTINGS.contains(&key.as_str()) || value.len() > 2000 { return Err(AppError::internal("setting")); }
        let a = s.hub.archive()?;
        a.set_setting(&key, &value)?;
        match key.as_str() {
            "copies" if value != "1" => a.remove_copies()?,
            "copies" => a.touch(),
            "currency" | "monthFirst" | "mine" => { a.guess_inbox()?; }
            _ => {}
        }
        told(&s, "docs", Ok(()))
    }

    // ---- Archive ----
    fn archive_open(s, path: String) -> Overview { s.open(Path::new(&path))?; overview(&s) }
    fn sample_open(s, fresh: bool) -> Overview {
        let papers = s.handle.path().resource_dir().map(|d| d.join("sample")).map_err(AppError::internal)?;
        #[cfg(debug_assertions)]
        let papers = if papers.join("papers.json").exists() { papers } else { PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("resources/sample") };
        s.open_sample(&papers, fresh)?;
        overview(&s)
    }
    fn archive_close(s) -> Overview {
        s.hub.set_archive(None);
        if let Some(p) = s.prefs().archive { s.open(Path::new(&p))?; }
        overview(&s)
    }
    fn counts(s) -> [i64; 4] { s.hub.archive()?.counts() }
    fn reading_pause(s, on: bool) -> () {
        s.hub.paused.store(on, Ordering::Relaxed);
        s.hub.nudge();
        Ok(())
    }
    fn focus_doc(s, id: i64) -> () { s.hub.focus.store(id, Ordering::Relaxed); Ok(()) }
    fn job_stop(s) -> () { s.stop.store(true, Ordering::Relaxed); Ok(()) }

    // ---- Drawers ----
    fn drawers(s) -> Vec<Drawer> { s.hub.archive()?.drawers() }
    fn drawer_add(s, name: String) -> i64 { told(&s, "drawers", s.hub.archive()?.drawer_add(&name)) }
    fn drawer_rename(s, id: i64, name: String) -> () { told(&s, "docs", s.hub.archive()?.drawer_rename(id, &name)) }
    fn drawer_sort(s, ids: Vec<i64>) -> () { told(&s, "drawers", s.hub.archive()?.drawer_sort(&ids)) }
    fn drawer_remove(s, id: i64) -> () { told(&s, "drawers", s.hub.archive()?.drawer_remove(id)) }
    fn drawer_reveal(s, id: i64) -> () {
        let a = s.hub.archive()?;
        let d = a.drawers()?.into_iter().find(|d| d.id == id).ok_or_else(AppError::missing)?;
        let p = a.root.join(d.folder);
        std::fs::create_dir_all(&p)?;
        open_outside(&s, &p, false)
    }
    fn drawer_lock_new(s, id: i64, passphrase: String) -> () {
        let r = s.job(|stop| s.hub.archive()?.lock_new(id, &passphrase, |d, t| { s.progress("lock", d, t, ""); if stop.load(Ordering::Relaxed) { Err(AppError::cancelled()) } else { Ok(()) } }));
        s.hub.renderer.forget(None);
        told(&s, "docs", r)
    }
    fn drawer_unlock(s, id: i64, passphrase: String) -> usize { told(&s, "docs", s.hub.archive()?.unlock(id, &passphrase)) }
    fn drawer_relock(s, id: i64) -> () {
        let r = s.hub.archive()?.relock(id);
        s.hub.renderer.forget(None);
        crate::pages::forget();
        told(&s, "docs", r)
    }
    fn drawer_passphrase(s, id: i64, old: String, new: String) -> () { s.hub.archive()?.change_passphrase(id, &old, &new) }
    fn drawer_lock_remove(s, id: i64) -> () {
        let r = s.job(|stop| s.hub.archive()?.remove_lock(id, |d, t| { s.progress("unlock", d, t, ""); if stop.load(Ordering::Relaxed) { Err(AppError::cancelled()) } else { Ok(()) } }));
        told(&s, "docs", r)
    }

    // ---- Adding ----
    fn add_files(s, paths: Vec<String>, languages: Option<String>) -> Vec<Added> {
        let a = s.hub.archive()?;
        s.job(|stop| {
            let mut list = Vec::new();
            for p in paths {
                let p = PathBuf::from(p);
                if p.is_dir() { gather(&p, &mut list, 0) } else { list.push(p) }
            }
            let mut out = Vec::new();
            for (i, p) in list.iter().enumerate() {
                let name = p.file_name().unwrap_or_default().to_string_lossy().to_string();
                s.progress("add", i, list.len(), &name);
                if stop.load(Ordering::Relaxed) { break; }
                match a.add_file(p, &Origin { kind: "file", languages: languages.clone(), ..Default::default() }, stop) {
                    Ok(v) => out.extend(v),
                    Err(e) if e.code == "cancelled" => break,
                    Err(e) => out.push(Added::Skipped { name, why: format!("{} {}", e.message, e.hint) }),
                }
                s.hub.nudge();
                if i % 5 == 4 { s.hub.tell("docs"); }
            }
            s.progress("add", list.len(), list.len(), "");
            told(&s, "docs", Ok(out))
        })
    }
    fn scanners(_s) -> Vec<ScannerInfo> { scanner().list() }
    fn scan(s, settings: ScanSettings) -> Vec<Added> {
        let a = s.hub.archive()?;
        s.job(|stop| {
            let mut sheets = Vec::new();
            let mut bad = None;
            let r = scanner().scan(&settings, stop, &mut |raw| {
                match image::load_from_memory(&raw).map(|i| i.to_rgb8()) {
                    Ok(i) => {
                        let p = crate::core::imaging::Picture::from_rgb(&i);
                        match p.jpeg(92) {
                            Ok(jpeg) => sheets.push(Sheet { jpeg, w: p.w, h: p.h, dpi: settings.dpi as f32, words: vec![] }),
                            Err(e) => bad = Some(e),
                        }
                    }
                    Err(e) => bad = Some(AppError::damaged(e)),
                }
                s.progress("scan", sheets.len(), 0, "");
            });
            if sheets.is_empty() { r?; return Err(bad.unwrap_or_else(|| AppError::new("scanner", "The scanner sent no pages.", "Check the paper and try again."))); }
            // Whatever did come out of the scanner is kept, also after a paper jam.
            let name = format!("Scan {}.pdf", stamp());
            let mut out = vec![a.add_bytes(&pdf::from_pictures(sheets)?, &name, &Origin { kind: "scan", ..Default::default() })?];
            if let Some(e) = r.err().or(bad) && e.code != "cancelled" { out.push(Added::Skipped { name: "The rest of the stack".into(), why: format!("{} {}", e.message, e.hint) }); }
            s.hub.nudge();
            told(&s, "docs", Ok(out))
        })
    }
    fn separators_save(s, path: String, count: usize) -> () { intake::write_atomic(&target(s.hub.archive().ok().as_deref(), &path, "pdf")?, &pdf::separators(count.clamp(1, 20))?) }

    // ---- Watched folders ----
    fn watched(s) -> Vec<Watched> { s.hub.archive()?.watched() }
    fn watch_count(_s, path: String) -> usize { Archive::watch_count(Path::new(&path)) }
    fn watch_add(s, path: String, after: String, existing: bool) -> usize { s.hub.archive()?.watch_add(Path::new(&path), &after, existing) }
    fn watch_set(s, id: i64, enabled: bool, after: String) -> () { s.hub.archive()?.watch_set(id, enabled, &after) }
    fn watch_remove(s, id: i64) -> () { s.hub.archive()?.watch_remove(id) }

    // ---- Lists ----
    fn search(s, text: String, state: Option<String>, sort: String) -> Found { s.hub.archive()?.search(&text, state.as_deref(), &sort) }
    fn rows(s, ids: Vec<i64>, text: String) -> Vec<DocRow> { s.hub.archive()?.rows(&ids, &text) }
    fn detail(s, id: i64) -> Detail { s.hub.archive()?.detail(id) }
    fn marks(s, id: i64, page: i64, text: String) -> Vec<[f32; 4]> { s.hub.archive()?.marks(id, page, &text) }
    fn page_words(s, id: i64, page: i64) -> Vec<crate::core::text::Word> { s.hub.archive()?.page_text(id, page) }
    fn known(s, what: String) -> Vec<(String, i64)> { s.hub.archive()?.known(&what) }
    fn searches(s) -> Vec<(i64, String, String)> { s.hub.archive()?.searches() }
    fn search_save(s, name: String, query: String) -> i64 { s.hub.archive()?.search_save(&name, &query) }
    fn search_delete(s, id: i64) -> () { s.hub.archive()?.search_delete(id) }

    // ---- Filing ----
    fn file_doc(s, id: i64, slip: Slip) -> Filed { let a = s.hub.archive()?; let r = a.file(id, &slip); s.forget_page(&a, id);
        // What was just learned helps the papers still waiting. The next one is on screen already, so this runs beside it.
        if r.as_ref().is_ok_and(|f| !f.learned.is_empty()) {
            let hub = s.hub.clone();
            std::thread::spawn(move || { if a.guess_inbox().is_ok() { hub.tell("docs"); } });
        }
        told(&s, "docs", r)
    }
    fn file_unchecked(s, ids: Vec<i64>) -> usize { told(&s, "docs", s.hub.archive()?.file_unchecked(&ids)) }
    fn move_docs(s, ids: Vec<i64>, drawer: i64) -> () { told(&s, "docs", s.hub.archive()?.move_to(&ids, drawer)) }
    fn tag_docs(s, ids: Vec<i64>, tag: String, on: bool) -> () { told(&s, "docs", s.hub.archive()?.tag(&ids, &tag, on)) }
    fn discard(s, ids: Vec<i64>) -> () { told(&s, "docs", s.hub.archive()?.discard(&ids)) }
    fn restore(s, ids: Vec<i64>) -> () { told(&s, "docs", s.hub.archive()?.restore(&ids)) }
    fn purge(s, ids: Vec<i64>) -> usize { told(&s, "docs", s.hub.archive()?.purge(&ids)) }
    fn undo(s) -> Option<(String, Vec<i64>)> { told(&s, "docs", s.hub.archive()?.undo()) }
    fn undo_label(s) -> Option<String> { Ok(s.hub.archive()?.undo_label()) }

    // ---- Pages ----
    fn page_turn(s, id: i64, page: usize, by: i32) -> () { let r = s.hub.archive()?.page_turn(id, page, by); s.hub.nudge(); told(&s, "docs", r) }
    fn page_level(s, id: i64, page: usize, skew: f32) -> () { let r = s.hub.archive()?.page_level(id, page, skew); s.hub.nudge(); told(&s, "docs", r) }
    fn page_show(s, id: i64, page: usize, show: bool) -> () { told(&s, "docs", s.hub.archive()?.page_show(id, page, show)) }
    fn read_again(s, id: i64, languages: Option<String>) -> () { let r = s.hub.archive()?.read_again(id, languages.as_deref()); s.hub.nudge(); told(&s, "docs", r) }
    fn password_set(s, id: i64, password: String) -> () {
        let a = s.hub.archive()?;
        s.forget_page(&a, id);
        let r = a.set_password(id, &password);
        s.hub.nudge();
        told(&s, "docs", r)
    }
    fn split(s, id: i64, groups: Vec<Vec<usize>>) -> Vec<i64> { let r = s.hub.archive()?.split(id, &groups, &s.hub.renderer); s.hub.nudge(); told(&s, "docs", r) }
    fn unsplit(s, keep: i64) -> i64 { let r = s.hub.archive()?.unsplit(keep); s.hub.nudge(); told(&s, "docs", r) }

    // ---- Out of the archive ----
    fn open_doc(s, id: i64) -> () {
        let p = s.hub.archive()?.path_of(id)?;
        if p.extension().is_some_and(|e| e == "age") { return Err(AppError::new("locked_open", "This document is encrypted on disk, so other programs cannot open it.", "Use “Save a copy” to put a readable copy where you want it.")); }
        open_outside(&s, &p, false)
    }
    fn reveal_doc(s, id: i64) -> () { let p = s.hub.archive()?.path_of(id)?; open_outside(&s, &p, true) }
    fn reveal_keep(s, path: String) -> () {
        let a = s.hub.archive()?;
        let p = a.root.join(&path);
        if path.contains("..") || Path::new(&path).is_absolute() || !p.is_file() { return Err(AppError::missing()); }
        open_outside(&s, &p, true)
    }
    fn reveal_archive(s) -> () { let a = s.hub.archive()?; open_outside(&s, &a.root, false) }
    /// The licence or the notices of other people's software, as installed.
    fn licence_open(s, which: String) -> () {
        let (name, dev) = match which.as_str() { "own" => ("licences/LICENSE.txt", "../LICENSE"), "others" => ("licences/THIRD-PARTY.md", "../THIRD-PARTY.md"), _ => return Err(AppError::internal("licence")) };
        let p = crate::resource(&s.handle, name, dev);
        if !p.is_file() { return Err(AppError::missing()); }
        open_outside(&s, &p, true)
    }
    fn link_open(s, url: String) -> () {
        let ok = crate::LINKS.contains(&url.as_str()) || retention::ADVICE.iter().any(|a| a.url == url);
        if !ok { return Err(AppError::internal("unknown link")); }
        if quiet() { (s.hub.emit)("would-open", serde_json::json!(url)); return Ok(()); }
        use tauri_plugin_opener::OpenerExt;
        s.handle.opener().open_url(url, None::<&str>).map_err(AppError::internal)
    }
    fn save_copy(s, id: i64, path: String, searchable: bool) -> () {
        let a = s.hub.archive()?;
        let ext = if searchable { "pdf".to_string() } else { a.open_for_view(id)?.1 };
        let to = target(Some(&a), &path, &ext)?;
        let data = if searchable { a.searchable(id, &s.hub.renderer)? } else { a.bytes(id)? };
        intake::write_atomic(&to, &data)
    }
    fn save_copies(s, ids: Vec<i64>, dir: String, searchable: bool) -> usize {
        let a = s.hub.archive()?;
        let dir = folder(&a, &dir)?;
        s.job(|stop| {
            let rows = a.rows(&ids, "")?;
            for (i, r) in rows.iter().enumerate() {
                if stop.load(Ordering::Relaxed) { return Err(AppError::cancelled()); }
                s.progress("copy", i, rows.len(), &r.name);
                let (data, ext) = if searchable { (a.searchable(r.id, &s.hub.renderer)?, "pdf") } else { (a.bytes(r.id)?, r.ext.as_str()) };
                let name = r.name.trim_end_matches(".age");
                intake::write_atomic(&intake::free_name(&dir, &names::clean(&stem_of(name), names::MAX_STEM), ext, None), &data)?;
            }
            s.progress("copy", rows.len(), rows.len(), "");
            Ok(rows.len())
        })
    }
    fn list_save(s, ids: Vec<i64>, path: String) -> () {
        let a = s.hub.archive()?;
        let to = target(Some(&a), &path, "csv")?;
        let mut o = String::from("\u{feff}Date,Sender,Type,Title,Amount,Currency,Tags,File\r\n");
        for r in a.rows(&ids, "")? {
            let cells = [r.date.unwrap_or_default(), r.sender.unwrap_or_default(), r.kind.unwrap_or_default(), r.title.unwrap_or_default(), r.amount.map(money).unwrap_or_default(), r.currency.unwrap_or_default(), r.tags.join("; "), r.name];
            o.push_str(&cells.iter().map(|c| csv(c)).collect::<Vec<_>>().join(","));
            o.push_str("\r\n");
        }
        intake::write_atomic(&to, o.as_bytes())
    }

    // ---- Reminders ----
    fn reminders(s, done: bool) -> Vec<ReminderRow> { s.hub.archive()?.reminders(done) }
    fn reminder_done(s, id: i64, doc: i64, done: bool) -> () { told(&s, "reminders", s.hub.archive()?.reminder_done(id, doc, done)) }
    fn reminder_move(s, id: i64, doc: i64, date: String) -> () { told(&s, "reminders", s.hub.archive()?.reminder_move(id, doc, &date)) }
    fn calendar_save(s, ids: Vec<i64>, path: String) -> usize {
        let a = s.hub.archive()?;
        let to = target(Some(&a), &path, "ics")?;
        let v: Vec<ics::Event> = a.reminders(false)?.into_iter().filter(|r| ids.is_empty() || ids.contains(&r.id)).map(|r| ics::Event {
            uid: format!("{}-{}-{}@filewren", r.doc, r.id, r.date),
            summary: match &r.sender { Some(x) => format!("{}: {x}", r.kind), None => r.kind.clone() },
            description: format!("{}{}", r.name, if r.note.is_empty() { String::new() } else { format!("\n{}", r.note) }),
            date: r.date, lead_days: r.lead,
        }).collect();
        let t = time::OffsetDateTime::now_utc();
        let stamp = format!("{:04}{:02}{:02}T{:02}{:02}{:02}Z", t.year(), u8::from(t.month()), t.day(), t.hour(), t.minute(), t.second());
        intake::write_atomic(&to, ics::calendar(&v, &stamp).as_bytes())?;
        Ok(v.len())
    }

    // ---- Lookout ----
    fn lookout(s) -> Arc<Look> { s.hub.archive()?.look() }
    fn finding_mind(s, key: String, what: String, until: Option<String>) -> () { told(&s, "docs", s.hub.archive()?.mind(&key, &what, until.as_deref())) }
    fn bank_lines(s, doc: i64) -> Vec<BankLine> {
        let a = s.hub.archive()?;
        let l = a.look()?;
        l.lines.get(&doc).map(|x| x.1.clone()).ok_or_else(AppError::missing)
    }
    fn bank_mark(s, doc: i64, key: String, what: String, paper: Option<i64>, every: bool) -> () { told(&s, "docs", s.hub.archive()?.bank_mark(doc, &key, &what, paper, every)) }
    fn letter_draft(s, fill: Fill) -> Draft { let a = s.hub.archive()?; Ok(letter::draft(&Fill { today: a.day(), ..fill })) }
    fn letter_save(s, text: String, path: String) -> () {
        if text.len() > 20_000 { return Err(AppError::new("letter", "That letter is too long.", "Shorten it, or write it in a word processor.")); }
        intake::write_atomic(&target(s.hub.archive().ok().as_deref(), &path, "pdf")?, &pdf::letter(&text)?)
    }
    fn trust_sender(s, sender: String, yes: bool) -> () {
        let a = s.hub.archive()?;
        told(&s, "docs", a.trust(&sender, yes))
    }

    // ---- Rules ----
    fn rules(s) -> Vec<Rule> { s.hub.archive()?.rules() }
    fn rule_save(s, id: Option<i64>, field: String, phrase: String, target: String, value: String) -> i64 { let a = s.hub.archive()?; let r = a.rule_save(id, &field, &phrase, &target, &value)?; a.guess_inbox()?; told(&s, "docs", Ok(r)) }
    fn rule_switch(s, id: i64, on: bool) -> () { let a = s.hub.archive()?; a.rule_switch(id, on)?; a.guess_inbox()?; told(&s, "docs", Ok(())) }
    fn rule_delete(s, id: i64) -> () { let a = s.hub.archive()?; a.rule_delete(id)?; a.guess_inbox()?; told(&s, "docs", Ok(())) }

    // ---- Bundles ----
    fn bundles(s) -> Vec<Bundle> { s.hub.archive()?.bundles() }
    fn bundle_save(s, id: Option<i64>, name: String, purpose: String, query: String, note: String) -> i64 { told(&s, "bundles", s.hub.archive()?.bundle_save(id, &name, &purpose, &query, &note)) }
    fn bundle_delete(s, id: i64) -> () { told(&s, "bundles", s.hub.archive()?.bundle_delete(id)) }
    fn bundle_set(s, id: i64, docs: Vec<i64>) -> () { told(&s, "bundles", s.hub.archive()?.bundle_set(id, &docs)) }
    fn bundle_write(s, id: i64, path: String, zip: bool) -> () {
        let a = s.hub.archive()?;
        let to = target(Some(&a), &path, if zip { "zip" } else { "pdf" })?;
        let b = a.bundles()?.into_iter().find(|b| b.id == id).ok_or_else(AppError::missing)?;
        s.job(|stop| {
            let step = |d, t| s.progress("bundle", d, t, "");
            let data = if zip { a.bundle_zip(&b.docs, stop, step)? } else { a.bundle_pdf(&b.name, &b.note, &b.docs, &s.hub.renderer, stop, step)? };
            intake::write_atomic(&to, &data)
        })
    }

    // ---- Care ----
    fn verify(s) -> Report {
        let a = s.hub.archive()?;
        let r = s.job(|stop| a.verify(stop, |d, t| s.progress("verify", d, t, "")))?;
        a.set_setting("verified", &now().to_string())?;
        told(&s, "docs", Ok(r))
    }
    fn adopt(s, paths: Vec<String>) -> usize {
        let a = s.hub.archive()?;
        if paths.iter().any(|p| p.contains("..") || Path::new(p).is_absolute() || p.starts_with(OWN)) { return Err(AppError::missing()); }
        let r = a.adopt(&paths);
        s.hub.nudge();
        told(&s, "docs", r)
    }
    fn export_all(s, dir: String) -> usize {
        let a = s.hub.archive()?;
        let dir = folder(&a, &dir)?;
        s.job(|stop| a.export_all(&intake::free_name(&dir, &format!("Filewren export {}", today()), "", None), stop, |d, t| s.progress("export", d, t, "")))
    }
}

fn stamp() -> String {
    let t = time::OffsetDateTime::now_local().unwrap_or_else(|_| time::OffsetDateTime::now_utc());
    format!("{:04}-{:02}-{:02} {:02}.{:02}.{:02}", t.year(), u8::from(t.month()), t.day(), t.hour(), t.minute(), t.second())
}

/// Files of a dropped folder, a few levels deep.
fn gather(dir: &Path, out: &mut Vec<PathBuf>, depth: usize) {
    let mut v: Vec<_> = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).collect();
    v.sort();
    for p in v {
        if p.is_dir() {
            if depth < 6 { gather(&p, out, depth + 1) }
        } else {
            let e = crate::engine::archive::ext_of(&p.to_string_lossy());
            if crate::engine::archive::DOCUMENTS.contains(&e.as_str()) || crate::engine::archive::EMAILS.contains(&e.as_str()) { out.push(p) }
        }
    }
}
