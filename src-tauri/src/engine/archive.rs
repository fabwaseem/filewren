// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum
//! The archive: a plain folder of drawers, and the catalogue that describes it.
use crate::core::extract::Facts;
use crate::core::parse::{self, Money};
use crate::core::{intake, names};
use crate::db;
use crate::error::{AppError, Res};
use age::pq::Identity;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

pub const INBOX: &str = "Inbox";
pub const DISCARDED: &str = "Discarded";
pub const KEPT: &str = "Kept originals";
/// Our own corner of the archive folder: a copy of the catalogue for moving to another computer.
pub const OWN: &str = ".filewren";
pub const INDEX: &str = "Filewren index.csv";

pub const DOCUMENTS: &[&str] = &["pdf", "jpg", "jpeg", "png", "tif", "tiff", "webp", "bmp", "gif"];
pub const EMAILS: &[&str] = &["eml", "msg"];

const FIRST_DRAWERS: &[&str] = &["Household", "Money", "Tax", "Insurance", "Health", "Car", "Work", "Warranties", "Family", "Other"];

pub fn now() -> i64 {
    time::OffsetDateTime::now_utc().unix_timestamp()
}

pub fn today() -> String {
    let d = time::OffsetDateTime::now_local().unwrap_or_else(|_| time::OffsetDateTime::now_utc()).date();
    parse::format_iso(d)
}

pub struct Archive {
    pub root: PathBuf,
    /// The invented papers for trying things out.
    pub sample: bool,
    pub(super) db: Mutex<Connection>,
    pub(super) keys: Mutex<HashMap<i64, Arc<Identity>>>,
    /// Passwords of protected PDFs, for this session only.
    pub passwords: Mutex<HashMap<i64, String>>,
    pub(super) undo: Mutex<Vec<Undo>>,
    pub(super) lookout: Mutex<super::lookout::Memory>,
    /// The index file and the copy of the catalogue need writing.
    pub dirty: AtomicBool,
}

pub struct Undo {
    pub label: String,
    docs: Vec<(i64, Value)>,
    rules: Vec<serde_json::Map<String, Value>>,
    new_rules: Vec<i64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Drawer {
    pub id: i64,
    pub name: String,
    pub folder: String,
    pub count: i64,
    /// Has a passphrase.
    pub locked: bool,
    /// Its passphrase was given in this session.
    pub open: bool,
}

/// What a person entered on the filing slip.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Slip {
    pub date: Option<String>,
    pub sender: Option<String>,
    pub kind: Option<String>,
    pub title: Option<String>,
    pub amount: Option<Money>,
    pub drawer: Option<i64>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub reminders: Vec<ReminderIn>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReminderIn {
    pub kind: String,
    pub date: String,
    pub lead: i64,
    #[serde(default)]
    pub note: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase", tag = "result")]
pub enum Added {
    New { id: i64, name: String },
    Duplicate { id: i64, name: String, of: String, #[serde(rename = "where")] place: String },
    Skipped { name: String, why: String },
}

#[derive(Debug, Clone, Default)]
pub struct Origin {
    pub kind: &'static str,
    pub path: Option<String>,
    pub keep: Option<i64>,
    pub languages: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Filed {
    pub learned: Vec<Learned>,
    /// This sender has been read right every time. It could file itself from now on.
    pub offer: Option<String>,
    pub path: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Learned {
    pub id: i64,
    pub text: String,
}

pub fn ext_of(name: &str) -> String {
    Path::new(name).extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}

pub fn stem_of(name: &str) -> String {
    Path::new(name).file_stem().map(|e| e.to_string_lossy().to_string()).unwrap_or_default()
}

/// The first bytes tell what a file is, whatever it is called.
pub fn looks_like(ext: &str, head: &[u8]) -> bool {
    match ext {
        "pdf" => head.windows(5).any(|w| w == b"%PDF-"),
        "jpg" | "jpeg" => head.starts_with(&[0xFF, 0xD8]),
        "png" => head.starts_with(b"\x89PNG"),
        "tif" | "tiff" => head.starts_with(b"II") || head.starts_with(b"MM"),
        "webp" => head.starts_with(b"RIFF"),
        "bmp" => head.starts_with(b"BM"),
        "gif" => head.starts_with(b"GIF8"),
        _ => true,
    }
}

fn head(p: &Path) -> Res<Vec<u8>> {
    use std::io::Read;
    let mut v = Vec::new();
    std::fs::File::open(p)?.take(1024).read_to_end(&mut v)?;
    Ok(v)
}

const MOST_EMAIL: u64 = 200 << 20;

impl Archive {
    /// Open the archive in `root`, creating what is missing. The catalogue itself lives in `db_path`.
    pub fn open(root: &Path, db_path: Option<&Path>, sample: bool) -> Res<Archive> {
        std::fs::create_dir_all(root)?;
        let saved = root.join(OWN).join("catalogue.db");
        if let Some(p) = db_path
            && !p.exists()
            && saved.exists()
        {
            // Moved here from another computer.
            std::fs::copy(&saved, p)?;
        }
        let c = db::open(db_path)?;
        let a = Archive { root: root.to_path_buf(), sample, db: Mutex::new(c), keys: Default::default(), passwords: Default::default(), undo: Default::default(), lookout: Default::default(), dirty: AtomicBool::new(true) };
        for d in [INBOX, OWN] {
            std::fs::create_dir_all(root.join(d))?;
        }
        a.first_drawers()?;
        a.recover()?;
        Ok(a)
    }

    pub(super) fn c(&self) -> MutexGuard<'_, Connection> {
        self.db.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn touch(&self) {
        self.dirty.store(true, Ordering::Relaxed);
    }

    pub fn setting(&self, key: &str) -> Res<Option<String>> {
        db::setting(&self.c(), key)
    }
    pub fn set_setting(&self, key: &str, value: &str) -> Res<()> {
        db::set_setting(&self.c(), key, value)
    }
    pub fn settings(&self) -> Res<HashMap<String, String>> {
        let c = self.c();
        let mut s = c.prepare("SELECT key, value FROM settings")?;
        Ok(s.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?)
    }

    fn first_drawers(&self) -> Res<()> {
        let c = self.c();
        if db::setting(&c, "made")?.is_none() {
            for (i, n) in FIRST_DRAWERS.iter().enumerate() {
                c.execute("INSERT INTO drawers (name, folder, sort) VALUES (?1, ?1, ?2)", params![n, i as i64])?;
            }
            db::set_setting(&c, "made", &now().to_string())?;
        }
        Ok(())
    }

    /// Put right whatever a crash or power cut left halfway. Originals are never deleted here.
    fn recover(&self) -> Res<()> {
        intake::clear_partials(&self.root.join(INBOX));
        let c = self.c();
        c.execute("UPDATE docs SET reading = 'waiting' WHERE reading = 'reading'", [])?;
        let moving: Vec<(i64, String, String)> = c.prepare("SELECT id, path, moving_to FROM docs WHERE moving_to IS NOT NULL")?.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<Result<_, _>>()?;
        for (id, from, to) in moving {
            let done = !self.root.join(&from).exists() && self.root.join(&to).exists();
            c.execute("UPDATE docs SET path = ?2, moving_to = NULL WHERE id = ?1", params![id, if done { &to } else { &from }])?;
        }
        // A copy that arrived safely but was not written down yet.
        let known: std::collections::HashSet<String> = c.prepare("SELECT path FROM docs")?.query_map([], |r| r.get::<_, String>(0))?.collect::<Result<_, _>>()?;
        let mut found = Vec::new();
        for e in std::fs::read_dir(self.root.join(INBOX))?.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if e.path().is_file() && DOCUMENTS.contains(&ext_of(&name).as_str()) && !known.contains(&format!("{INBOX}/{name}")) {
                found.push((e.path(), name));
            }
        }
        drop(c);
        for (p, name) in found {
            let (sha256, bytes) = intake::hash_file(&p, &AtomicBool::new(false))?;
            self.write_down(&intake::Taken { path: p, sha256, bytes }, &name, &Origin { kind: "found", ..Default::default() })?;
        }
        Ok(())
    }

    // ---- Drawers ----

    pub fn drawers(&self) -> Res<Vec<Drawer>> {
        let c = self.c();
        let keys = self.keys.lock().unwrap_or_else(|e| e.into_inner());
        let mut s = c.prepare_cached("SELECT d.id, d.name, d.folder, d.recipient IS NOT NULL, (SELECT count(*) FROM main.docs x WHERE x.drawer = d.id AND x.state = 'filed') + (SELECT count(*) FROM sealed z WHERE z.drawer = d.id) FROM drawers d ORDER BY d.sort, d.id")?;
        Ok(s.query_map([], |r| Ok(Drawer { id: r.get(0)?, name: r.get(1)?, folder: r.get(2)?, locked: r.get(3)?, count: r.get(4)?, open: true }))?.collect::<Result<Vec<_>, _>>()?.into_iter().map(|d| Drawer { open: !d.locked || keys.contains_key(&d.id), ..d }).collect())
    }

    fn folder_free(&self, c: &Connection, name: &str, but: Option<i64>) -> Res<String> {
        let folder = names::clean(name, 60);
        let low = folder.to_lowercase();
        let own = [INBOX, DISCARDED, KEPT, OWN].iter().any(|o| o.to_lowercase() == low);
        let taken = c.prepare_cached("SELECT 1 FROM drawers WHERE (lower(folder) = lower(?1) OR lower(name) = lower(?2)) AND id IS NOT ?3")?.exists(params![folder, name, but])?;
        if own || taken {
            return Err(AppError::new("drawer_name", format!("There is already a folder called “{folder}”."), "Choose another name."));
        }
        Ok(folder)
    }

    pub fn drawer_add(&self, name: &str) -> Res<i64> {
        let name = name.trim();
        if name.is_empty() {
            return Err(AppError::new("drawer_name", "A drawer needs a name.", "Type one, such as “House” or “School”."));
        }
        let c = self.c();
        let folder = self.folder_free(&c, name, None)?;
        c.execute("INSERT INTO drawers (name, folder, sort) VALUES (?1, ?2, (SELECT coalesce(max(sort), 0) + 1 FROM drawers))", params![name, folder])?;
        self.touch();
        Ok(c.last_insert_rowid())
    }

    pub fn drawer_rename(&self, id: i64, name: &str) -> Res<()> {
        let name = name.trim();
        let c = self.c();
        let old: String = c.query_row("SELECT folder FROM drawers WHERE id = ?1", [id], |r| r.get(0))?;
        let folder = self.folder_free(&c, name, Some(id))?;
        let (from, to) = (self.root.join(&old), self.root.join(&folder));
        if from != to && from.exists() {
            if to.exists() && !old.eq_ignore_ascii_case(&folder) {
                return Err(AppError::new("drawer_name", format!("There is already a folder called “{folder}” in the archive."), "Choose another name."));
            }
            std::fs::rename(&from, &to).map_err(|_| AppError::new("busy", "The folder of this drawer could not be renamed.", "Close files that are open from it, then try again."))?;
        }
        let cut = old.chars().count() as i64 + 1;
        let t = c.unchecked_transaction()?;
        t.execute("UPDATE drawers SET name = ?2, folder = ?3 WHERE id = ?1", params![id, name, folder])?;
        for s in ["main.docs", "vault.docs", "main.sealed"] {
            t.execute(&format!("UPDATE {s} SET path = ?2 || substr(path, ?3) WHERE drawer = ?1 AND substr(path, 1, ?3) = ?4"), params![id, folder, cut, format!("{old}/")])?;
        }
        for s in ["main", "vault"] {
            t.execute(&format!("UPDATE {s}.docs SET copy = ?2 || substr(copy, ?3) WHERE drawer = ?1 AND copy IS NOT NULL"), params![id, folder, cut])?;
        }
        t.commit()?;
        self.touch();
        Ok(())
    }

    pub fn drawer_sort(&self, ids: &[i64]) -> Res<()> {
        let c = self.c();
        for (i, id) in ids.iter().enumerate() {
            c.execute("UPDATE drawers SET sort = ?2 WHERE id = ?1", params![id, i as i64])?;
        }
        Ok(())
    }

    pub fn drawer_remove(&self, id: i64) -> Res<()> {
        let d = self.drawers()?.into_iter().find(|d| d.id == id).ok_or_else(AppError::missing)?;
        if d.count > 0 {
            return Err(AppError::new("drawer_full", format!("“{}” still holds {} document{}.", d.name, d.count, if d.count == 1 { "" } else { "s" }), "Move them to another drawer first."));
        }
        let c = self.c();
        c.execute("DELETE FROM rules WHERE target = 'drawer' AND value = ?1", [id.to_string()])?;
        c.execute("DELETE FROM drawers WHERE id = ?1", [id])?;
        // Only goes if it is empty; anything else in there belongs to the person.
        let _ = std::fs::remove_dir(self.root.join(&d.folder));
        Ok(())
    }

    // ---- Taking things in ----

    pub fn count(&self) -> Res<i64> {
        Ok(self.c().query_row("SELECT (SELECT count(*) FROM main.docs WHERE state != 'discarded') + (SELECT count(*) FROM sealed)", [], |r| r.get(0))?)
    }

    fn duplicate(&self, c: &Connection, sha: &str) -> Res<Option<(i64, String, String)>> {
        Ok(c.prepare_cached("SELECT id, path, state FROM v_docs WHERE sha256 = ?1 ORDER BY state = 'discarded' LIMIT 1")?.query_row([sha], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).optional()?)
    }

    fn write_down(&self, t: &intake::Taken, name: &str, o: &Origin) -> Res<i64> {
        let c = self.c();
        let rel = self.relative(&t.path);
        c.execute(
            "INSERT INTO docs (state, path, ext, source_name, source_path, source_kind, sha256, bytes, added, keep, languages) VALUES ('inbox', ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![rel, ext_of(&rel), name, o.path, o.kind, t.sha256, t.bytes as i64, now(), o.keep, o.languages],
        )?;
        let id = c.last_insert_rowid();
        c.execute("INSERT INTO events (doc, at, what) VALUES (?1, ?2, ?3)", params![id, now(), "Copied in and checked against the source"])?;
        self.touch();
        Ok(id)
    }

    pub fn relative(&self, p: &Path) -> String {
        p.strip_prefix(&self.root).unwrap_or(p).to_string_lossy().replace('\\', "/")
    }

    fn added(&self, t: intake::Taken, name: &str, o: &Origin) -> Res<Added> {
        let dup = self.duplicate(&self.c(), &t.sha256)?;
        if let Some((id, path, state)) = dup {
            // Byte for byte the same as one we hold, and that one is still there: our second copy can go.
            let held = self.bytes(id).is_ok_and(|b| intake::hash_bytes(&b) == t.sha256);
            if held {
                intake::release(&t.path);
                std::fs::remove_file(&t.path)?;
                return Ok(Added::Duplicate { id, name: name.into(), of: stem_of(&path), place: state });
            }
        }
        let id = self.write_down(&t, name, o)?;
        Ok(Added::New { id, name: name.into() })
    }

    /// Add one file. The file itself is only read.
    pub fn add_file(&self, src: &Path, o: &Origin, stop: &AtomicBool) -> Res<Vec<Added>> {
        let name = src.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let ext = ext_of(&name);
        let skip = |why: &str| Ok(vec![Added::Skipped { name: name.clone(), why: why.into() }]);
        if src.starts_with(&self.root) {
            return skip("It is already inside your archive folder.");
        }
        if EMAILS.contains(&ext.as_str()) {
            return self.add_email(src, &name, &ext, stop);
        }
        if !DOCUMENTS.contains(&ext.as_str()) {
            return skip(if ext == "heic" || ext == "heif" { "HEIC photos cannot be read. Save it as JPEG first." } else { "This kind of file is not supported. PDFs, pictures and emails are." });
        }
        if !looks_like(&ext, &head(src)?) {
            return skip("The file is damaged, or is something else with the wrong ending.");
        }
        let t = intake::take_file(src, &self.root.join(INBOX), &names::clean(&stem_of(&name), names::MAX_STEM), &ext, stop)?;
        Ok(vec![self.added(t, &name, &Origin { path: Some(src.to_string_lossy().into()), ..o.clone() })?])
    }

    pub fn add_bytes(&self, data: &[u8], name: &str, o: &Origin) -> Res<Added> {
        let ext = ext_of(name);
        if !DOCUMENTS.contains(&ext.as_str()) || !looks_like(&ext, &data[..data.len().min(1024)]) {
            return Ok(Added::Skipped { name: name.into(), why: "This kind of file is not supported.".into() });
        }
        let t = intake::take_bytes(data, &self.root.join(INBOX), &names::clean(&stem_of(name), names::MAX_STEM), &ext)?;
        self.added(t, name, o)
    }

    fn add_email(&self, src: &Path, name: &str, ext: &str, stop: &AtomicBool) -> Res<Vec<Added>> {
        // An email is taken apart in memory, so its size has a limit. Mail servers stop far earlier.
        if std::fs::metadata(src)?.len() > MOST_EMAIL {
            return Ok(vec![Added::Skipped { name: name.into(), why: "This email is larger than 200 MB. Save its attachments and add those.".into() }]);
        }
        let raw = std::fs::read(src)?;
        let m = if ext == "eml" { crate::core::mail::eml(&raw) } else { crate::core::mail::msg(&raw) }?;
        // Small pictures are signatures and logos, not documents.
        let wanted: Vec<&(String, Vec<u8>)> = m.attachments.iter().filter(|(n, d)| { let e = ext_of(n); e == "pdf" || (DOCUMENTS.contains(&e.as_str()) && d.len() > 20_000) }).collect();
        if wanted.is_empty() {
            return Ok(vec![Added::Skipped { name: name.into(), why: "This email has no PDF or picture attached.".into() }]);
        }
        let sha = intake::hash_bytes(&raw);
        let have: Option<i64> = self.c().query_row("SELECT id FROM keeps WHERE sha256 = ?1", [&sha], |r| r.get(0)).optional()?;
        let keep = match have {
            Some(id) => id,
            None => {
                let t = intake::take_file(src, &self.root.join(KEPT).join("Emails"), &names::clean(&stem_of(name), names::MAX_STEM), ext, stop)?;
                let c = self.c();
                c.execute("INSERT INTO keeps (what, path, name, sha256, added, sender, date, subject) VALUES ('email', ?1, ?2, ?3, ?4, ?5, ?6, ?7)", params![self.relative(&t.path), name, t.sha256, now(), m.from, m.date, m.subject])?;
                c.last_insert_rowid()
            }
        };
        wanted.into_iter().map(|(n, d)| self.add_bytes(d, n, &Origin { kind: "email", path: Some(src.to_string_lossy().into()), keep: Some(keep), languages: None })).collect()
    }

    // ---- Reading originals ----

    /// Where a document's file is, whether its drawer is open or not.
    pub fn path_of(&self, id: i64) -> Res<PathBuf> {
        let c = self.c();
        let p: Option<String> = c.prepare_cached("SELECT path FROM v_docs WHERE id = ?1")?.query_row([id], |r| r.get(0)).optional()?;
        let p = match p {
            Some(p) => p,
            None => c.prepare_cached("SELECT path FROM sealed WHERE doc = ?1")?.query_row([id], |r| r.get(0)).optional()?.ok_or_else(AppError::missing)?,
        };
        Ok(self.root.join(p))
    }

    /// The original, exactly as it came in. Locked documents are decrypted in memory only.
    pub fn bytes(&self, id: i64) -> Res<Vec<u8>> {
        let path = self.path_of(id)?;
        let raw = std::fs::read(&path).map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                AppError::new("gone", format!("“{}” is not in its folder any more.", path.file_name().unwrap_or_default().to_string_lossy()), "If you moved it yourself, run “Check the archive” in Settings to find it again.")
            } else {
                e.into()
            }
        })?;
        let drawer: Option<i64> = self.c().prepare_cached("SELECT drawer FROM sealed WHERE doc = ?1")?.query_row([id], |r| r.get(0)).optional()?;
        match drawer {
            None => Ok(raw),
            Some(d) => crate::core::seal::decrypt(&*self.key(d)?, &raw),
        }
    }

    pub(super) fn key(&self, drawer: i64) -> Res<Arc<Identity>> {
        self.keys.lock().unwrap_or_else(|e| e.into_inner()).get(&drawer).cloned().ok_or_else(|| AppError::new("locked", "This drawer is locked.", "Unlock it with its passphrase first."))
    }

    pub fn note(&self, id: i64, what: &str) -> Res<()> {
        let c = self.c();
        if db::home(&c, id)? == "main" {
            c.execute("INSERT INTO events (doc, at, what) VALUES (?1, ?2, ?3)", params![id, now(), what])?;
        }
        Ok(())
    }

    // ---- Filing ----

    fn wanted_place(&self, c: &Connection, id: i64) -> Res<(PathBuf, String, String)> {
        let s = db::home(c, id)?;
        type Text = Option<String>;
        let (state, date, sender, kind, title, ext, source, folder): (String, Text, Text, Text, Text, String, String, Text) = c.query_row(
            &format!("SELECT state, date, sender, kind, title, ext, source_name, (SELECT folder FROM drawers WHERE id = drawer) FROM {s}.docs WHERE id = ?1"),
            [id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?)),
        )?;
        let fallback = stem_of(&source);
        if state == "inbox" {
            return Ok((self.root.join(INBOX), names::clean(&fallback, names::MAX_STEM), ext));
        }
        let stem = names::document(&names::Parts { date: date.as_deref(), sender: sender.as_deref(), kind: kind.as_deref(), title: title.as_deref(), fallback: &fallback });
        if state == "discarded" {
            return Ok((self.root.join(DISCARDED), stem, ext));
        }
        let year = date.as_deref().and_then(|d| d.get(..4)).unwrap_or("No date");
        Ok((self.root.join(folder.unwrap_or_else(|| "Other".into())).join(year), stem, ext))
    }

    /// Bring the file's place and name in line with its details.
    pub(super) fn settle(&self, id: i64) -> Res<()> {
        let c = self.c();
        if db::home(&c, id)? != "main" {
            return Ok(());
        }
        let (dir, stem, ext) = self.wanted_place(&c, id)?;
        let from: String = c.query_row("SELECT path FROM docs WHERE id = ?1", [id], |r| r.get(0))?;
        let old = self.root.join(&from);
        let to = intake::free_name(&dir, &stem, &ext, Some(&old));
        if to == old {
            return Ok(());
        }
        let rel = self.relative(&to);
        // Written down first, so a power cut between the two steps is put right at the next start.
        c.execute("UPDATE docs SET moving_to = ?2 WHERE id = ?1", params![id, rel])?;
        match intake::move_file(&old, &to) {
            Ok(()) => c.execute("UPDATE docs SET path = ?2, moving_to = NULL WHERE id = ?1", params![id, rel])?,
            Err(e) => {
                c.execute("UPDATE docs SET moving_to = NULL WHERE id = ?1", [id])?;
                return Err(if e.code == "denied" { AppError::new("busy", "The file is in use by another program.", "Close it there, then try again. Nothing was changed.") } else { e });
            }
        };
        self.drop_copy(&c, id)?;
        // A year folder that has become empty is clutter.
        if let Some(p) = old.parent().filter(|p| p.parent() != Some(self.root.as_path()) && *p != self.root) {
            let _ = std::fs::remove_dir(p);
        }
        Ok(())
    }

    /// Remove the searchable copy we made earlier. It is made again when needed.
    pub(super) fn drop_copy(&self, c: &Connection, id: i64) -> Res<()> {
        let s = db::home(c, id)?;
        let copy: Option<String> = c.query_row(&format!("SELECT copy FROM {s}.docs WHERE id = ?1"), [id], |r| r.get(0))?;
        if let Some(p) = copy.filter(|p| p.contains(" (searchable)")) {
            let _ = std::fs::remove_file(self.root.join(p));
            c.execute(&format!("UPDATE {s}.docs SET copy = NULL WHERE id = ?1"), [id])?;
        }
        Ok(())
    }

    pub(super) fn before(&self, label: impl Into<String>, ids: &[i64]) -> Res<Undo> {
        let c = self.c();
        let docs = ids.iter().map(|id| Ok((*id, db::dump_doc(&c, *id, false)?))).collect::<Res<_>>()?;
        Ok(Undo { label: label.into(), docs, rules: db::dump(&c, "SELECT * FROM rules WHERE id != ?1", -1)?, new_rules: vec![] })
    }

    pub(super) fn remember(&self, u: Undo) {
        let mut g = self.undo.lock().unwrap_or_else(|e| e.into_inner());
        g.push(u);
        if g.len() > 50 {
            g.remove(0);
        }
    }

    pub fn undo_label(&self) -> Option<String> {
        self.undo.lock().unwrap_or_else(|e| e.into_inner()).last().map(|u| u.label.clone())
    }

    pub fn undo(&self) -> Res<Option<(String, Vec<i64>)>> {
        let Some(u) = self.undo.lock().unwrap_or_else(|e| e.into_inner()).pop() else { return Ok(None) };
        let mut ids = Vec::new();
        for (id, was) in &u.docs {
            {
                let c = self.c();
                let Ok(s) = db::home(&c, *id) else { continue };
                // The file stays where it is until `settle`, so keep today's path and reading.
                let now: (String, Option<String>, String, Option<String>, i64, i64, Option<String>) = c.query_row(&format!("SELECT path, copy, reading, read_error, pages, rev, languages FROM {s}.docs WHERE id = ?1"), [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?)))?;
                let t = c.unchecked_transaction()?;
                db::load_doc(&t, s, *id, was)?;
                t.execute(&format!("UPDATE {s}.docs SET path = ?2, copy = ?3, reading = ?4, read_error = ?5, pages = ?6, rev = ?7, languages = ?8, moving_to = NULL WHERE id = ?1"), params![id, now.0, now.1, now.2, now.3, now.4, now.5, now.6])?;
                t.commit()?;
            }
            self.settle(*id)?;
            self.reseal(*id)?;
            ids.push(*id);
        }
        let c = self.c();
        let t = c.unchecked_transaction()?;
        if !u.new_rules.is_empty() || !u.rules.is_empty() {
            for id in &u.new_rules {
                t.execute("DELETE FROM rules WHERE id = ?1", [id])?;
            }
            // Rules that were deleted by hand since then stay deleted.
            let have: Vec<i64> = t.prepare("SELECT id FROM rules")?.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
            let back: Vec<_> = u.rules.iter().filter(|r| r.get("id").and_then(Value::as_i64).is_some_and(|i| have.contains(&i))).cloned().collect();
            db::put_back(&t, "main.rules", &back)?;
        }
        t.commit()?;
        self.touch();
        Ok(Some((u.label, ids)))
    }

    fn check(slip: &Slip) -> Res<()> {
        for d in slip.date.iter().chain(slip.reminders.iter().map(|r| &r.date)) {
            if parse::parse_iso(d).is_none() {
                return Err(AppError::new("date", format!("“{d}” is not a date."), "Type it like 2026-03-14 or 14 March 2026."));
            }
        }
        Ok(())
    }

    /// Write the slip's values to the document. All of them count as checked by a person.
    fn write_slip(&self, c: &Connection, id: i64, slip: &Slip, state: &str) -> Res<()> {
        let s = db::home(c, id)?;
        let some = |v: &Option<String>| v.as_deref().map(str::trim).filter(|v| !v.is_empty()).map(str::to_string);
        let facts: String = c.query_row(&format!("SELECT facts FROM {s}.docs WHERE id = ?1"), [id], |r| r.get(0))?;
        let mut f: Facts = serde_json::from_str(&facts).unwrap_or_default();
        f.by_itself = false;
        f.checked = ["date", "sender", "kind", "title", "amount", "drawer", "tags"].map(String::from).to_vec();
        let t = c.unchecked_transaction()?;
        t.execute(
            &format!("UPDATE {s}.docs SET state = ?2, filed = CASE WHEN ?2 = 'filed' THEN coalesce(filed, ?3) ELSE filed END, date = ?4, sender = ?5, kind = ?6, title = ?7, amount = ?8, currency = ?9, drawer = ?10, notes = ?11, facts = ?12 WHERE id = ?1"),
            params![id, state, now(), slip.date, some(&slip.sender), some(&slip.kind), some(&slip.title), slip.amount.as_ref().map(|a| a.minor), slip.amount.as_ref().map(|a| a.currency.clone()), slip.drawer, slip.notes.trim(), serde_json::to_string(&f)?],
        )?;
        t.execute(&format!("DELETE FROM {s}.tags WHERE doc = ?1"), [id])?;
        for tag in slip.tags.iter().map(|t| t.trim()).filter(|t| !t.is_empty()) {
            t.execute(&format!("INSERT OR IGNORE INTO {s}.tags VALUES (?1, ?2)"), params![id, tag])?;
        }
        // Reminders that are already ticked off stay as a record.
        t.execute(&format!("DELETE FROM {s}.reminders WHERE doc = ?1 AND done IS NULL"), [id])?;
        for r in &slip.reminders {
            t.execute(&format!("INSERT INTO {s}.reminders (doc, kind, date, lead, note) VALUES (?1, ?2, ?3, ?4, ?5)"), params![id, r.kind, r.date, r.lead.clamp(0, 365), r.note])?;
        }
        db::index_doc(&t, s, id)?;
        t.commit()?;
        Ok(())
    }

    /// File a document, or save changes to one that is filed already.
    pub fn file(&self, id: i64, slip: &Slip) -> Res<Filed> {
        Self::check(slip)?;
        let Some(drawer) = slip.drawer else {
            return Err(AppError::new("no_drawer", "Choose a drawer first.", "Press D, or click one of the drawers on the left."));
        };
        let target = self.drawers()?.into_iter().find(|d| d.id == drawer).ok_or_else(|| AppError::new("no_drawer", "That drawer no longer exists.", "Choose another one."))?;
        if !target.open {
            return Err(AppError::new("locked", format!("“{}” is locked.", target.name), "Unlock it with its passphrase, then file the document."));
        }
        let (was, sealed) = {
            let c = self.c();
            let s = db::home(&c, id)?;
            (c.query_row(&format!("SELECT state, coalesce(sender, ''), coalesce(kind, '') FROM {s}.docs WHERE id = ?1"), [id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)))?, s == "vault")
        };
        let mut u = self.before(if was.0 == "inbox" { "Filing" } else { "Changes" }, &[id])?;
        // Before anything is written over: a paper that filed itself and is corrected now ends the trust in its sender.
        self.trust_broken(id, slip)?;
        let offer = if was.0 != "inbox" || sealed || target.locked { None } else { self.trust_offer(id, slip)? };
        let learned = if sealed || target.locked { vec![] } else { self.learn(id, slip)? };
        u.new_rules = learned.iter().map(|l| l.id).filter(|i| !u.rules.iter().any(|r| r.get("id").and_then(Value::as_i64) == Some(*i))).collect();
        self.write_slip(&self.c(), id, slip, "filed")?;
        let moved = if sealed == target.locked && !sealed { self.settle(id) } else { self.change_lock(id, drawer, sealed, target.locked) };
        if let Err(e) = moved {
            // Put the details back, so the slip and the folder never disagree.
            self.remember(u);
            let _ = self.undo();
            return Err(e);
        }
        if sealed == target.locked {
            self.remember(u);
        }
        if was.0 == "inbox" {
            self.note(id, "Filed")?;
        }
        self.touch();
        Ok(Filed { learned, offer, path: self.relative(&self.path_of(id)?) })
    }

    /// File without a person looking. The guesses stay marked as guesses.
    pub fn file_unchecked(&self, ids: &[i64]) -> Res<usize> {
        let u = self.before(format!("Filing {} documents", ids.len()), ids)?;
        let mut n = 0;
        for id in ids {
            let done = self.c().execute("UPDATE docs SET state = 'filed', filed = ?2 WHERE id = ?1 AND state = 'inbox' AND drawer IS NOT NULL AND drawer NOT IN (SELECT id FROM drawers WHERE recipient IS NOT NULL)", params![id, now()])?;
            if done == 1 {
                self.settle(*id)?;
                self.note(*id, "Filed with the others, without checking")?;
                n += 1;
            }
        }
        self.remember(u);
        self.touch();
        Ok(n)
    }

    pub fn move_to(&self, ids: &[i64], drawer: i64) -> Res<()> {
        let d = self.drawers()?.into_iter().find(|d| d.id == drawer).ok_or_else(AppError::missing)?;
        if !d.open {
            return Err(AppError::new("locked", format!("“{}” is locked.", d.name), "Unlock it with its passphrase first."));
        }
        let u = self.before(format!("Moving to {}", d.name), ids)?;
        let mut undoable = true;
        for id in ids {
            let s = db::home(&self.c(), *id)?;
            self.c().execute(&format!("UPDATE {s}.docs SET drawer = ?2, state = 'filed', filed = coalesce(filed, ?3) WHERE id = ?1"), params![id, drawer, now()])?;
            if d.locked || s == "vault" {
                undoable = false;
                self.change_lock(*id, drawer, s == "vault", d.locked)?;
            } else {
                self.settle(*id)?;
            }
        }
        if undoable {
            self.remember(u);
        }
        self.touch();
        Ok(())
    }

    pub fn tag(&self, ids: &[i64], tag: &str, on: bool) -> Res<()> {
        let tag = tag.trim();
        if tag.is_empty() {
            return Ok(());
        }
        let u = self.before(format!("Tag “{tag}”"), ids)?;
        for id in ids {
            {
                let c = self.c();
                let s = db::home(&c, *id)?;
                c.execute(&if on { format!("INSERT OR IGNORE INTO {s}.tags VALUES (?1, ?2)") } else { format!("DELETE FROM {s}.tags WHERE doc = ?1 AND tag = ?2") }, params![id, tag])?;
                let (state, facts): (String, String) = c.query_row(&format!("SELECT state, facts FROM {s}.docs WHERE id = ?1"), [id], |r| Ok((r.get(0)?, r.get(1)?)))?;
                let mut f: Facts = serde_json::from_str(&facts).unwrap_or_default();
                if state == "inbox" && !f.checked.iter().any(|c| c == "tags") {
                    f.checked.push("tags".into());
                    c.execute(&format!("UPDATE {s}.docs SET facts = ?2 WHERE id = ?1"), params![id, serde_json::to_string(&f)?])?;
                }
                db::index_doc(&c, s, *id)?;
            }
            self.reseal(*id)?;
        }
        self.remember(u);
        self.touch();
        Ok(())
    }

    /// Set aside in the Discarded folder. Nothing is deleted.
    pub fn discard(&self, ids: &[i64]) -> Res<()> {
        let u = self.before(if ids.len() == 1 { "Discarding".to_string() } else { format!("Discarding {} documents", ids.len()) }, ids)?;
        for id in ids {
            let s = db::home(&self.c(), *id)?;
            self.c().execute(&format!("UPDATE {s}.docs SET state = 'discarded' WHERE id = ?1"), [id])?;
            self.settle(*id)?;
            self.reseal(*id)?;
            self.note(*id, "Discarded")?;
        }
        self.remember(u);
        self.touch();
        Ok(())
    }

    pub fn restore(&self, ids: &[i64]) -> Res<()> {
        let u = self.before("Bringing back", ids)?;
        for id in ids {
            let s = db::home(&self.c(), *id)?;
            self.c().execute(&format!("UPDATE {s}.docs SET state = CASE WHEN filed IS NULL OR drawer IS NULL THEN 'inbox' ELSE 'filed' END WHERE id = ?1"), [id])?;
            self.settle(*id)?;
            self.reseal(*id)?;
            self.note(*id, "Brought back")?;
        }
        self.remember(u);
        self.touch();
        Ok(())
    }

    /// Send discarded files to the system's trash and forget them.
    pub fn purge(&self, ids: &[i64]) -> Res<usize> {
        let mut n = 0;
        for id in ids {
            let path = self.path_of(*id)?;
            {
                let c = self.c();
                let s = db::home(&c, *id)?;
                let state: String = c.query_row(&format!("SELECT state FROM {s}.docs WHERE id = ?1"), [id], |r| r.get(0))?;
                if state != "discarded" {
                    continue;
                }
                self.drop_copy(&c, *id)?;
            }
            if path.exists() {
                intake::release(&path);
                if let Err(e) = trash::delete(&path) {
                    intake::protect(&path);
                    tracing::warn!(%e, "recycle bin");
                    return Err(AppError::new("recycle", "This file could not be moved to the system's trash.", "It is still in the Discarded folder of your archive. Delete it there yourself if you are sure."));
                }
            }
            let c = self.c();
            let t = c.unchecked_transaction()?;
            for s in ["main", "vault"] {
                db::delete_doc(&t, s, *id)?;
            }
            t.execute("DELETE FROM sealed WHERE doc = ?1", [id])?;
            t.execute("DELETE FROM bundle_docs WHERE doc = ?1", [id])?;
            t.execute("DELETE FROM events WHERE doc = ?1", [id])?;
            t.commit()?;
            n += 1;
        }
        // Undo steps that mention a file in the Recycle Bin can no longer be carried out.
        self.undo.lock().unwrap_or_else(|e| e.into_inner()).retain(|u| !u.docs.iter().any(|d| ids.contains(&d.0)));
        self.touch();
        Ok(n)
    }
}
