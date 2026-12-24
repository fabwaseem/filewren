// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum
//! Watched folders. A plain look every few seconds works the same on local disks, network drives and
//! folders that a scanner writes to, where change notifications are often missing.
use super::archive::{Added, Archive, DOCUMENTS, EMAILS, Origin, ext_of, stem_of};
use crate::core::{intake, names};
use crate::error::{AppError, Res};
use rusqlite::{OptionalExtension, params};
use serde::Serialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Watched {
    pub id: i64,
    pub path: String,
    /// `leave` or `move`
    pub after: String,
    pub enabled: bool,
    pub error: Option<String>,
}

/// Where taken files go if the person wants the folder kept empty.
pub const DONE: &str = "Added to Filewren";

struct Seen {
    path: PathBuf,
    bytes: i64,
    modified: i64,
}

fn look(dir: &Path) -> Res<Vec<Seen>> {
    let mut v = Vec::new();
    for e in std::fs::read_dir(dir)?.flatten() {
        let ext = ext_of(&e.file_name().to_string_lossy());
        if !DOCUMENTS.contains(&ext.as_str()) && !EMAILS.contains(&ext.as_str()) {
            continue;
        }
        let Ok(m) = e.metadata() else { continue };
        if m.is_file() && m.len() > 0 {
            let modified = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_millis() as i64).unwrap_or(0);
            v.push(Seen { path: e.path(), bytes: m.len() as i64, modified });
        }
    }
    v.sort_by_key(|s| s.modified);
    Ok(v)
}

/// Sizes and times from the last look. A file is taken once it has stopped changing.
#[derive(Default)]
pub struct Watcher(HashMap<PathBuf, (i64, i64)>);

impl Watcher {
    pub fn look(&mut self, a: &Archive) -> Res<Vec<Added>> {
        let mut out = Vec::new();
        for w in a.watched()?.into_iter().filter(|w| w.enabled) {
            let dir = PathBuf::from(&w.path);
            let list = match look(&dir) {
                Ok(l) => l,
                Err(_) => {
                    a.watch_error(w.id, Some("This folder cannot be reached right now. Filewren keeps trying."))?;
                    continue;
                }
            };
            let mut trouble = None;
            for s in list {
                if a.has_seen(&s.path, s.bytes, s.modified)? {
                    continue;
                }
                let calm = self.0.insert(s.path.clone(), (s.bytes, s.modified)) == Some((s.bytes, s.modified));
                if !calm {
                    continue;
                }
                match a.add_file(&s.path, &Origin { kind: "watch", ..Default::default() }, &AtomicBool::new(false)) {
                    Ok(v) => {
                        let safe = v.iter().all(|x| !matches!(x, Added::Skipped { .. }));
                        out.extend(v);
                        a.mark_seen(&s.path, s.bytes, s.modified)?;
                        if safe && w.after == "move" {
                            let name = s.path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                            let to = intake::free_name(&dir.join(DONE), &names::clean(&stem_of(&name), 200), &ext_of(&name), None);
                            if let Err(e) = intake::move_file(&s.path, &to) {
                                trouble = Some(format!("“{name}” was added, but could not be moved. {}", e.message));
                            }
                        }
                        self.0.remove(&s.path);
                    }
                    // Still open in the scanner program: look again in a moment.
                    Err(e) if matches!(e.code, "denied" | "changing" | "io") => {}
                    Err(e) => {
                        trouble = Some(format!("“{}”: {}", s.path.file_name().unwrap_or_default().to_string_lossy(), e.message));
                        a.mark_seen(&s.path, s.bytes, s.modified)?;
                    }
                }
            }
            if trouble != w.error {
                a.watch_error(w.id, trouble.as_deref())?;
            }
        }
        Ok(out)
    }
}

impl Archive {
    pub fn watched(&self) -> Res<Vec<Watched>> {
        let c = self.c();
        let mut s = c.prepare_cached("SELECT id, path, after, enabled, error FROM watched ORDER BY id")?;
        Ok(s.query_map([], |r| Ok(Watched { id: r.get(0)?, path: r.get(1)?, after: r.get(2)?, enabled: r.get(3)?, error: r.get(4)? }))?.collect::<Result<_, _>>()?)
    }

    pub fn watch_add(&self, path: &Path, after: &str, existing: bool) -> Res<usize> {
        if !path.is_absolute() || !path.is_dir() {
            return Err(AppError::new("not_folder", "That is not a folder.", "Choose the folder your scanner or browser saves to."));
        }
        if path.starts_with(&self.root) || self.root.starts_with(path) {
            return Err(AppError::new("inside", "Your archive and a watched folder cannot be inside one another.", "Choose a different folder."));
        }
        let list = look(path)?;
        self.c().execute("INSERT INTO watched (path, after) VALUES (?1, ?2) ON CONFLICT(path) DO UPDATE SET after = ?2, enabled = 1, error = NULL", params![path.to_string_lossy(), if after == "move" { "move" } else { "leave" }])?;
        if !existing {
            for s in &list {
                self.mark_seen(&s.path, s.bytes, s.modified)?;
            }
        }
        Ok(list.len())
    }

    /// How many files a folder holds that could be added.
    pub fn watch_count(path: &Path) -> Res<usize> {
        Ok(look(path)?.len())
    }

    pub fn watch_set(&self, id: i64, enabled: bool, after: &str) -> Res<()> {
        self.c().execute("UPDATE watched SET enabled = ?2, after = ?3, error = NULL WHERE id = ?1", params![id, enabled, if after == "move" { "move" } else { "leave" }])?;
        Ok(())
    }
    pub fn watch_remove(&self, id: i64) -> Res<()> {
        self.c().execute("DELETE FROM watched WHERE id = ?1", [id])?;
        Ok(())
    }
    fn watch_error(&self, id: i64, e: Option<&str>) -> Res<()> {
        self.c().execute("UPDATE watched SET error = ?2 WHERE id = ?1", params![id, e])?;
        Ok(())
    }
    fn has_seen(&self, p: &Path, bytes: i64, modified: i64) -> Res<bool> {
        Ok(self.c().prepare_cached("SELECT bytes, modified FROM seen WHERE path = ?1")?.query_row([p.to_string_lossy()], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?))).optional()? == Some((bytes, modified)))
    }
    fn mark_seen(&self, p: &Path, bytes: i64, modified: i64) -> Res<()> {
        self.c().execute("INSERT OR REPLACE INTO seen VALUES (?1, ?2, ?3)", params![p.to_string_lossy(), bytes, modified])?;
        Ok(())
    }
}
