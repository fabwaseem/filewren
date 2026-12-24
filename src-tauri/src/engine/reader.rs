// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum
//! Background reading: page by page, two documents at a time, and it can be paused at any moment.
use super::archive::{Added, Archive, INBOX, KEPT, Origin, now, stem_of};
use super::ocr::{self, Reader};
use super::render::{Lane, Renderer, turn_box};
use crate::core::imaging::{self, Picture};
use crate::core::pdf::{self, Sheet};
use crate::core::text::{self, Word};
use crate::core::{intake, names};
use crate::db;
use crate::error::{AppError, Res};
use rusqlite::{OptionalExtension, params};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{Arc, Condvar, Mutex, RwLock};
use std::time::Duration;

type Emit = Box<dyn Fn(&str, Value) + Send + Sync>;

/// What the whole program shares: the open archive, the page thread and the way to tell the window.
pub struct Hub {
    archive: RwLock<Option<Arc<Archive>>>,
    pub renderer: Renderer,
    pub language_data: PathBuf,
    pub emit: Emit,
    pub paused: AtomicBool,
    /// The document somebody is looking at is read first.
    pub focus: AtomicI64,
    wake: (Mutex<bool>, Condvar),
}

impl Hub {
    pub fn new(renderer: Renderer, language_data: PathBuf, emit: Emit) -> Hub {
        Hub { archive: RwLock::new(None), renderer, language_data, emit, paused: AtomicBool::new(false), focus: AtomicI64::new(0), wake: Default::default() }
    }
    pub fn archive(&self) -> Res<Arc<Archive>> {
        self.archive.read().unwrap_or_else(|e| e.into_inner()).clone().ok_or_else(|| AppError::new("no_archive", "No archive is open.", "Choose a folder for it first."))
    }
    pub fn set_archive(&self, a: Option<Arc<Archive>>) {
        *self.archive.write().unwrap_or_else(|e| e.into_inner()) = a;
        self.renderer.forget(None);
        self.nudge();
    }
    /// There may be something to read.
    pub fn nudge(&self) {
        if let Ok(mut g) = self.wake.0.lock() {
            *g = true;
        }
        self.wake.1.notify_all();
    }
    fn rest(&self, d: Duration) {
        if let Ok(g) = self.wake.0.lock()
            && let Ok((mut g, _)) = self.wake.1.wait_timeout_while(g, d, |w| !*w)
        {
            *g = false;
        }
    }
    fn current(&self, a: &Arc<Archive>) -> bool {
        self.archive().is_ok_and(|b| Arc::ptr_eq(a, &b))
    }
    pub fn tell(&self, what: &str) {
        (self.emit)("changed", json!({ "what": what }));
    }
}

/// Open documents are remembered by archive and number.
pub fn key(a: &Archive, id: i64) -> u64 {
    (a.root.to_string_lossy().bytes().fold(7u64, |h, b| h.wrapping_mul(31).wrapping_add(u64::from(b))) << 40) ^ id as u64
}

pub fn start(hub: &Arc<Hub>, readers: usize) {
    for i in 0..readers {
        let h = hub.clone();
        let spawned = std::thread::Builder::new().name(format!("reader-{i}")).stack_size(8 << 20).spawn(move || {
            let mut r = Reader::new(h.language_data.clone());
            loop {
                let next = if h.paused.load(Ordering::Relaxed) { None } else { h.archive().ok().and_then(|a| a.next_to_read(h.focus.load(Ordering::Relaxed)).ok().flatten().map(|id| (a, id))) };
                let Some((a, id)) = next else {
                    h.rest(Duration::from_millis(1500));
                    continue;
                };
                if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| read_document(&h, &a, id, &mut r))).is_err() {
                    tracing::error!(id, "reading panicked");
                    let _ = a.read_failed(id, "failed", "Something in this document stopped the reader. The original is safe.");
                    r = Reader::new(h.language_data.clone());
                }
                h.tell("docs");
            }
        });
        if let Err(e) = spawned {
            tracing::error!(%e, "reader thread");
        }
    }
}

fn read_document(h: &Hub, a: &Arc<Archive>, id: i64, r: &mut Reader) {
    match read_pages(h, a, id, r) {
        Ok(()) => {}
        Err(e) if e.code == "paused" => {
            let _ = a.read_again_later(id);
        }
        Err(e) if e.code == "missing" => {}
        Err(e) => {
            let state = if e.code.starts_with("password") { "password" } else { "failed" };
            let _ = a.read_failed(id, state, &format!("{} {}", e.message, e.hint));
        }
    }
}

struct Page {
    rotation: i32,
    skew: f32,
    blank: bool,
    scanned: bool,
    words: Vec<Word>,
    separator: bool,
}

fn read_pages(h: &Hub, a: &Arc<Archive>, id: i64, r: &mut Reader) -> Res<()> {
    let langs = a.languages_for(id)?;
    let k = key(a, id);
    let open = |a: &Arc<Archive>| { let a = a.clone(); move || a.open_for_view(id) };
    let count = h.renderer.with(Lane::Reading, k, open(a), |s| Ok(s.pages()))?;
    if count >= db::PAGE_ROOM as usize {
        return Err(AppError::new("too_long", "This document has too many pages.", "The original is kept. Split it with a PDF program first."));
    }
    let mut separators = Vec::new();
    let mut all_blank = true;
    for n in 0..count {
        if h.paused.load(Ordering::Relaxed) || !h.current(a) {
            return Err(AppError::new("paused", "Paused.", ""));
        }
        (h.emit)("reading", json!({ "id": id, "page": n + 1, "pages": count }));
        let old = a.page_state(id, n as i64)?;
        if let Some(o) = &old
            && !o.stale
        {
            all_blank &= o.blank;
            continue;
        }
        let fixed = old.filter(|o| o.fixed);
        let p = read_page(h, a, id, n, count, fixed.as_ref().map(|o| (o.rotation, o.skew)), &langs, r)?;
        if p.separator {
            separators.push(n);
        }
        all_blank &= p.blank;
        a.save_page(id, n as i64, &p, fixed.map(|f| f.hidden))?;
    }
    if all_blank {
        // A document must show something, even if it is only white paper.
        a.show_all(id)?;
    }
    if !separators.is_empty() {
        let mut groups: Vec<Vec<usize>> = vec![vec![]];
        for n in 0..count {
            if separators.contains(&n) {
                groups.push(vec![]);
            } else if let Some(g) = groups.last_mut() {
                g.push(n);
            }
        }
        groups.retain(|g| !g.is_empty());
        if groups.len() > 1 && a.is_waiting(id)? && !a.stays_whole(id) {
            a.split(id, &groups, &h.renderer)?;
            h.nudge();
            return Ok(());
        }
        if !groups.is_empty() {
            // One document with a separator sheet before or after it.
            a.hide_pages(id, &separators)?;
        }
    }
    a.guess(id)?;
    a.read_done(id, count)?;
    a.reseal(id)?;
    a.touch();
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn read_page(h: &Hub, a: &Arc<Archive>, id: i64, n: usize, count: usize, fixed: Option<(i32, f32)>, langs: &[String], r: &mut Reader) -> Res<Page> {
    let k = key(a, id);
    let a2 = a.clone();
    let (own, pic) = h.renderer.with(Lane::Reading, k, move || a2.open_for_view(id), move |s| {
        let own = s.words(n)?;
        // A few stray characters, such as a stamp from a fax machine, do not make a page readable.
        if own.iter().map(|w| w.text.chars().count()).sum::<usize>() >= 24 {
            return Ok((own, None));
        }
        let (w, _) = s.size(n)?;
        Ok((own, Some(s.draw(n, ((w * 300.0 / 72.0) as u32).clamp(1400, 3400))?)))
    })?;
    let turn = fixed.map_or(0, |f| f.0);
    let Some(pic) = pic else {
        let words = if turn == 0 { own } else { own.into_iter().map(|w| { let b = turn_box([w.x, w.y, w.x + w.w, w.y + w.h], turn); Word { x: b[0], y: b[1], w: b[2] - b[0], h: b[3] - b[1], ..w } }).collect() };
        return Ok(Page { rotation: turn, skew: 0.0, blank: false, scanned: false, words, separator: false });
    };
    let pic = pic.turned(turn);
    let g = pic.grey();
    let ink = imaging::ink(&g);
    if ink < imaging::SURELY_BLANK && own.is_empty() {
        return Ok(Page { rotation: turn, skew: 0.0, blank: true, scanned: true, words: vec![], separator: false });
    }
    if count > 1 && imaging::is_separator(&g) {
        return Ok(Page { rotation: turn, skew: 0.0, blank: true, scanned: true, words: vec![], separator: true });
    }
    let lean = |p: &Picture| imaging::skew(&p.grey());
    let mut skew = fixed.map_or_else(|| lean(&pic), |f| f.1);
    let mut words = r.read(&pic.clone().straightened(-skew).grey(), langs)?;
    let mut rotation = turn;
    let aspect = |p: &Picture| p.w as f32 / p.h.max(1) as f32;
    let first = ocr::quality(&words, aspect(&pic));
    if fixed.is_none() && first < 60.0 && ink > 0.002 {
        // Hardly a word was readable. Perhaps the sheet lay sideways or upside down.
        let small = pic.small(1300);
        let mut best = (first.max(8.0) * 1.4, 0);
        for t in [180, 90, 270] {
            let p = small.clone().turned(t);
            let s = lean(&p);
            let shape = aspect(&p);
            let q = ocr::quality(&r.read(&p.straightened(-s).grey(), langs)?, shape);
            if q > best.0 {
                best = (q, t);
            }
        }
        if best.1 != 0 {
            rotation = best.1;
            let p = pic.turned(best.1);
            skew = lean(&p);
            words = r.read(&p.straightened(-skew).grey(), langs)?;
        }
    }
    let blank = ink < imaging::MAYBE_BLANK && !words.iter().any(|w| w.conf >= 55 && w.text.chars().filter(|c| c.is_alphanumeric()).count() >= 2);
    Ok(Page { rotation, skew, blank, scanned: true, words, separator: false })
}

pub struct PageState {
    pub rotation: i32,
    pub skew: f32,
    pub hidden: bool,
    pub blank: bool,
    pub fixed: bool,
    pub stale: bool,
}

impl Archive {
    /// Take the next document off the pile.
    fn next_to_read(&self, focus: i64) -> Res<Option<i64>> {
        let c = self.c();
        for s in ["main", "vault"] {
            let id = c.prepare_cached(&format!("UPDATE {s}.docs SET reading = 'reading' WHERE id = (SELECT id FROM {s}.docs WHERE reading = 'waiting' AND state != 'discarded' ORDER BY id = ?1 DESC, id LIMIT 1) RETURNING id"))?.query_row([focus], |r| r.get(0)).optional()?;
            if id.is_some() {
                return Ok(id);
            }
        }
        Ok(None)
    }

    pub fn open_for_view(&self, id: i64) -> Res<(Vec<u8>, String, Option<String>)> {
        let ext: String = self.c().prepare_cached("SELECT ext FROM v_docs WHERE id = ?1")?.query_row([id], |r| r.get(0)).optional()?.ok_or_else(AppError::missing)?;
        Ok((self.bytes(id)?, ext, self.passwords.lock().unwrap_or_else(|e| e.into_inner()).get(&id).cloned()))
    }

    fn languages_for(&self, id: i64) -> Res<Vec<String>> {
        let own: Option<String> = self.c().query_row("SELECT languages FROM v_docs WHERE id = ?1", [id], |r| r.get(0)).optional()?.ok_or_else(AppError::missing)?;
        let set = own.or(self.setting("languages")?).unwrap_or_else(|| "eng".into());
        Ok(set.split(',').map(str::trim).filter(|s| !s.is_empty()).map(String::from).collect())
    }

    fn is_waiting(&self, id: i64) -> Res<bool> {
        Ok(self.c().query_row("SELECT 1 FROM main.docs WHERE id = ?1 AND state = 'inbox'", [id], |_| Ok(())).optional()?.is_some())
    }

    pub fn page_state(&self, id: i64, n: i64) -> Res<Option<PageState>> {
        Ok(self.c().prepare_cached("SELECT rotation, skew, hidden, blank, fixed, stale FROM v_pages WHERE doc = ?1 AND n = ?2")?.query_row([id, n], |r| Ok(PageState { rotation: r.get(0)?, skew: r.get(1)?, hidden: r.get(2)?, blank: r.get(3)?, fixed: r.get(4)?, stale: r.get(5)? })).optional()?)
    }

    fn save_page(&self, id: i64, n: i64, p: &Page, hidden: Option<bool>) -> Res<()> {
        let conf = p.scanned.then(|| if p.words.is_empty() { 0 } else { p.words.iter().map(|w| i64::from(w.conf)).sum::<i64>() / p.words.len() as i64 });
        let body = text::join(&p.words);
        let c = self.c();
        let s = db::home(&c, id)?;
        let t = c.unchecked_transaction()?;
        t.execute(
            &format!("INSERT OR REPLACE INTO {s}.pages (doc, n, rotation, skew, blank, hidden, scanned, conf, boxes, text, fixed, stale) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, 0)"),
            params![id, n, p.rotation, f64::from(p.skew), p.blank, hidden.unwrap_or(p.blank), p.scanned, conf, text::pack(&p.words), body, hidden.is_some()],
        )?;
        db::index_page(&t, s, id, n, &body)?;
        t.commit()?;
        Ok(())
    }

    fn on_pages(&self, id: i64, set: &str, pages: Option<&[usize]>) -> Res<()> {
        let c = self.c();
        let s = db::home(&c, id)?;
        match pages {
            None => {
                c.execute(&format!("UPDATE {s}.pages SET {set} WHERE doc = ?1"), [id])?;
            }
            Some(p) => {
                for n in p {
                    c.execute(&format!("UPDATE {s}.pages SET {set} WHERE doc = ?1 AND n = ?2"), params![id, *n as i64])?;
                }
            }
        }
        c.execute(&format!("UPDATE {s}.docs SET rev = rev + 1 WHERE id = ?1"), [id])?;
        self.drop_copy(&c, id)
    }

    fn show_all(&self, id: i64) -> Res<()> {
        self.on_pages(id, "hidden = 0", None)
    }
    pub fn hide_pages(&self, id: i64, pages: &[usize]) -> Res<()> {
        self.on_pages(id, "hidden = 1, fixed = 1", Some(pages))
    }

    pub fn page_show(&self, id: i64, n: usize, show: bool) -> Res<()> {
        if !show {
            let left: i64 = self.c().query_row("SELECT count(*) FROM v_pages WHERE doc = ?1 AND hidden = 0 AND n != ?2", params![id, n as i64], |r| r.get(0))?;
            if left == 0 {
                return Err(AppError::new("last_page", "This is the only page left.", "To set the whole document aside, discard it instead."));
            }
        }
        self.on_pages(id, if show { "hidden = 0, fixed = 1" } else { "hidden = 1, fixed = 1" }, Some(&[n]))?;
        self.reseal(id)
    }

    /// Turn a page and read it again. The original stays as it is; only the view and copies change.
    pub fn page_turn(&self, id: i64, n: usize, by: i32) -> Res<()> {
        self.on_pages(id, &format!("rotation = (rotation + {} + 360) % 360, fixed = 1, stale = 1", by.rem_euclid(360)), Some(&[n]))?;
        self.wait_again(id)
    }

    pub fn page_level(&self, id: i64, n: usize, skew: f32) -> Res<()> {
        self.on_pages(id, &format!("skew = {:.2}, fixed = 1, stale = 1", skew.clamp(-10.0, 10.0)), Some(&[n]))?;
        self.wait_again(id)
    }

    fn wait_again(&self, id: i64) -> Res<()> {
        let c = self.c();
        let s = db::home(&c, id)?;
        c.execute(&format!("UPDATE {s}.docs SET reading = 'waiting', read_error = NULL WHERE id = ?1"), [id])?;
        Ok(())
    }

    pub fn read_again(&self, id: i64, languages: Option<&str>) -> Res<()> {
        if let Some(l) = languages {
            let c = self.c();
            let s = db::home(&c, id)?;
            c.execute(&format!("UPDATE {s}.docs SET languages = ?2 WHERE id = ?1"), params![id, l])?;
        }
        self.on_pages(id, "stale = 1", None)?;
        self.wait_again(id)
    }

    pub fn set_password(&self, id: i64, password: &str) -> Res<()> {
        self.passwords.lock().unwrap_or_else(|e| e.into_inner()).insert(id, password.to_string());
        self.wait_again(id)
    }

    fn read_again_later(&self, id: i64) -> Res<()> {
        self.wait_again(id)
    }

    fn read_failed(&self, id: i64, state: &str, why: &str) -> Res<()> {
        let c = self.c();
        let s = db::home(&c, id)?;
        c.execute(&format!("UPDATE {s}.docs SET reading = ?2, read_error = ?3, rev = rev + 1 WHERE id = ?1"), params![id, state, why])?;
        Ok(())
    }

    fn read_done(&self, id: i64, pages: usize) -> Res<()> {
        let c = self.c();
        let s = db::home(&c, id)?;
        // If a page was turned meanwhile, the document stays on the pile.
        c.execute(&format!("UPDATE {s}.docs SET reading = CASE WHEN EXISTS (SELECT 1 FROM {s}.pages WHERE doc = ?1 AND stale = 1) THEN 'waiting' ELSE 'done' END, read_error = NULL, pages = ?2, rev = rev + 1 WHERE id = ?1"), params![id, pages as i64])?;
        Ok(())
    }

    /// Cut a stack into documents. The scan it came from is kept whole.
    pub fn split(&self, id: i64, groups: &[Vec<usize>], r: &Renderer) -> Res<Vec<i64>> {
        let (ext, source, sha, langs): (String, String, String, Option<String>) = self.c().query_row("SELECT ext, source_name, sha256, languages FROM main.docs WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).optional()?.ok_or_else(|| AppError::new("locked_split", "Documents in a locked drawer cannot be split.", "Move it to an ordinary drawer first."))?;
        if groups.len() < 2 || groups.iter().any(Vec::is_empty) {
            return Err(AppError::new("split", "There is nothing to split here.", "Choose a page after the first one."));
        }
        let data = self.bytes(id)?;
        if intake::hash_bytes(&data) != sha {
            return Err(AppError::new("altered", "This file is no longer the one that came in.", "Run “Check the archive” in Settings. Nothing was changed."));
        }
        let pw = self.passwords.lock().unwrap_or_else(|e| e.into_inner()).get(&id).cloned();
        let mut parts = Vec::new();
        for g in groups {
            let made = if ext == "pdf" {
                pdf::extract(&data, pw.as_deref(), g)?
            } else {
                let (d, e, g) = (data.clone(), ext.clone(), g.clone());
                pdf::from_pictures(r.with(Lane::Reading, key(self, id), move || Ok((d, e, None)), move |s| g.iter().map(|n| { let p = s.draw(*n, 5000)?; Ok(Sheet { jpeg: p.jpeg(93)?, w: p.w, h: p.h, dpi: p.w as f32 * 72.0 / 595.0, words: vec![] }) }).collect())?)?
            };
            if pdf::count(&made)? != g.len() {
                return Err(AppError::damaged("split page count"));
            }
            parts.push(made);
        }
        let stem = names::clean(&stem_of(&source), 90);
        // The whole stack first gets its safe place, then the parts arrive.
        let from = self.path_of(id)?;
        let to = intake::free_name(&self.root.join(KEPT).join("Split stacks"), &stem, &ext, None);
        let keep = {
            let c = self.c();
            intake::move_file(&from, &to)?;
            c.execute("INSERT INTO keeps (what, path, name, sha256, added) VALUES ('stack', ?1, ?2, ?3, ?4)", params![self.relative(&to), source, sha, now()])?;
            c.last_insert_rowid()
        };
        let mut ids = Vec::new();
        for (i, p) in parts.iter().enumerate() {
            match self.add_bytes(p, &format!("{stem} part {}.pdf", i + 1), &Origin { kind: "stack", keep: Some(keep), languages: langs.clone(), path: None })? {
                Added::New { id, .. } | Added::Duplicate { id, .. } => ids.push(id),
                Added::Skipped { why, .. } => return Err(AppError::internal(why)),
            }
        }
        let c = self.c();
        let t = c.unchecked_transaction()?;
        db::delete_doc(&t, "main", id)?;
        t.execute("DELETE FROM events WHERE doc = ?1", [id])?;
        t.commit()?;
        drop(c);
        r.forget(Some(key(self, id)));
        self.undo.lock().unwrap_or_else(|e| e.into_inner()).retain(|_| false);
        self.touch();
        Ok(ids)
    }

    /// Undo a split: the whole scan returns to the inbox and its parts are set aside.
    pub fn unsplit(&self, keep: i64) -> Res<i64> {
        let (path, name, sha): (String, String, String) = self.c().query_row("SELECT path, name, sha256 FROM keeps WHERE id = ?1 AND what = 'stack'", [keep], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).optional()?.ok_or_else(AppError::missing)?;
        let parts: Vec<i64> = self.c().prepare("SELECT id FROM v_docs WHERE keep = ?1 AND state != 'discarded'")?.query_map([keep], |r| r.get(0))?.collect::<Result<_, _>>()?;
        let to = intake::free_name(&self.root.join(INBOX), &names::clean(&stem_of(&name), names::MAX_STEM), &super::archive::ext_of(&path), None);
        let bytes = std::fs::metadata(self.root.join(&path))?.len();
        intake::move_file(&self.root.join(&path), &to)?;
        let id = {
            let c = self.c();
            let rel = self.relative(&to);
            c.execute("INSERT INTO docs (state, path, ext, source_name, source_kind, sha256, bytes, added) VALUES ('inbox', ?1, ?2, ?3, 'file', ?4, ?5, ?6)", params![rel, super::archive::ext_of(&rel), name, sha, bytes as i64, now()])?;
            let id = c.last_insert_rowid();
            c.execute("DELETE FROM keeps WHERE id = ?1", [keep])?;
            c.execute("UPDATE docs SET keep = NULL WHERE keep = ?1", [keep])?;
            id
        };
        self.discard(&parts)?;
        // It would only be split again, so its separator sheets are simply left out this time.
        self.set_setting(&format!("whole:{id}"), "1")?;
        Ok(id)
    }

    pub fn stays_whole(&self, id: i64) -> bool {
        self.setting(&format!("whole:{id}")).ok().flatten().is_some()
    }
}
