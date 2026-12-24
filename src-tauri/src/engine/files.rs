// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum
//! Copies for people: searchable PDFs, the plain index, the check of the whole archive.
use super::archive::{Archive, DOCUMENTS, INBOX, INDEX, OWN, Origin, ext_of, stem_of, today};
use super::render::{Lane, Renderer};
use crate::core::pdf::{self, Sheet, Side};
use crate::core::{intake, text};
use crate::db;
use crate::error::{AppError, Res};
use rusqlite::params;
use serde::Serialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

/// One CSV cell. A leading = + - or @ would run as a formula in a spreadsheet.
pub fn csv(s: &str) -> String {
    let s = if s.starts_with(['=', '+', '@', '\t']) || (s.starts_with('-') && s.parse::<f64>().is_err()) { format!("'{s}") } else { s.to_string() };
    if s.contains([',', '"', '\n', '\r', ';']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s }
}

pub fn money(minor: i64) -> String {
    format!("{}{}.{:02}", if minor < 0 { "-" } else { "" }, minor.abs() / 100, minor.abs() % 100)
}

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub checked: usize,
    pub good: usize,
    /// Moved or renamed in a file manager and found again by their contents.
    pub found_again: Vec<String>,
    pub missing: Vec<Problem>,
    pub altered: Vec<Problem>,
    /// Files in the archive folders that are not in the catalogue.
    pub strays: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct Problem {
    pub id: i64,
    pub path: String,
}

impl Archive {
    fn sides(&self, id: i64) -> Res<Vec<Side>> {
        let c = self.c();
        let mut s = c.prepare_cached("SELECT rotation, skew, hidden, scanned, text, boxes FROM v_pages WHERE doc = ?1 ORDER BY n")?;
        Ok(s.query_map([id], |r| {
            let scanned: bool = r.get(3)?;
            let words = if scanned { text::unpack(&r.get::<_, String>(4)?, &r.get::<_, Option<Vec<u8>>>(5)?.unwrap_or_default()) } else { vec![] };
            Ok(Side { rotation: r.get(0)?, skew: r.get(1)?, hidden: r.get(2)?, words })
        })?
        .collect::<Result<_, _>>()?)
    }

    /// The document as a tidy, searchable PDF. The original is only read.
    pub fn searchable(&self, id: i64, r: &Renderer) -> Res<Vec<u8>> {
        let sides = self.sides(id)?;
        if sides.is_empty() {
            return Err(AppError::new("unread", "This document has not been read yet.", "Wait until it has been read, then try again."));
        }
        let ext: String = self.c().query_row("SELECT ext FROM v_docs WHERE id = ?1", [id], |r| r.get(0))?;
        let data = self.bytes(id)?;
        if ext == "pdf" {
            let pw = self.passwords.lock().unwrap_or_else(|e| e.into_inner()).get(&id).cloned();
            match pdf::searchable(&data, pw.as_deref(), &sides) {
                Ok(v) => return Ok(v),
                Err(e) if e.code == "damaged" => tracing::warn!(id, "copy made from pictures instead"),
                Err(e) => return Err(e),
            }
        }
        // Photos, and PDFs too unusual to take apart: a picture of each page with its text over it.
        let pw = self.passwords.lock().unwrap_or_else(|e| e.into_inner()).get(&id).cloned();
        let sheets = r.with(Lane::Reading, u64::MAX - id as u64, move || Ok((data, ext, pw)), move |s| {
            let mut v = Vec::new();
            for (n, side) in sides.into_iter().enumerate().filter(|(_, s)| !s.hidden) {
                let (w, _) = s.size(n)?;
                let p = s.draw(n, (w * 200.0 / 72.0) as u32)?.turned(side.rotation).straightened(-side.skew);
                v.push(Sheet { jpeg: p.jpeg(86)?, w: p.w, h: p.h, dpi: if side.rotation % 180 == 0 { p.w as f32 * 72.0 / w } else { p.h as f32 * 72.0 / w }, words: side.words });
            }
            Ok(v)
        })?;
        r.forget(Some(u64::MAX - id as u64));
        if sheets.is_empty() {
            return Err(AppError::new("all_blank", "Every page of this document is set aside as blank.", "Bring at least one page back first."));
        }
        pdf::from_pictures(sheets)
    }

    /// Keep a searchable copy beside each scan, if the person asked for that.
    pub fn refresh_copies(&self, r: &Renderer) -> Res<()> {
        if self.setting("copies")?.as_deref() != Some("1") {
            return Ok(());
        }
        let ids: Vec<i64> = self.c().prepare_cached("SELECT id FROM main.docs d WHERE state = 'filed' AND copy IS NULL AND reading = 'done' AND EXISTS (SELECT 1 FROM main.pages p WHERE p.doc = d.id AND p.scanned = 1) LIMIT 20")?.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
        for id in ids {
            let made = self.searchable(id, r);
            let path = self.path_of(id)?;
            let name = format!("{} (searchable).pdf", stem_of(&path.to_string_lossy()));
            let to = path.with_file_name(&name);
            let rel = match made {
                Ok(data) if !to.exists() => {
                    intake::write_atomic(&to, &data)?;
                    self.relative(&to)
                }
                // Remembered as "none", or it would be tried for ever.
                _ => String::new(),
            };
            self.c().execute("UPDATE main.docs SET copy = ?2 WHERE id = ?1", params![id, rel])?;
        }
        Ok(())
    }

    pub fn remove_copies(&self) -> Res<()> {
        let ids: Vec<i64> = self.c().prepare("SELECT id FROM main.docs WHERE copy IS NOT NULL")?.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
        for id in ids {
            let c = self.c();
            self.drop_copy(&c, id)?;
            c.execute("UPDATE main.docs SET copy = NULL WHERE id = ?1", [id])?;
        }
        Ok(())
    }

    /// The list of documents anybody can open in a spreadsheet, and a spare copy of the catalogue.
    pub fn write_index(&self) -> Res<()> {
        if !self.dirty.swap(false, Ordering::Relaxed) {
            return Ok(());
        }
        let mut o = String::from("\u{feff}Date,Sender,Type,Title,Amount,Currency,Tags,Drawer,File,SHA-256\r\n");
        {
            let c = self.c();
            let mut s = c.prepare_cached("SELECT date, sender, kind, title, amount, currency, (SELECT group_concat(tag, ' | ') FROM main.tags WHERE doc = d.id), (SELECT name FROM drawers WHERE id = d.drawer), path, sha256 FROM main.docs d WHERE state = 'filed' ORDER BY date DESC, id")?;
            let mut rows = s.query([])?;
            while let Some(r) = rows.next()? {
                let t = |i: usize| r.get::<_, Option<String>>(i).map(Option::unwrap_or_default);
                let line = [t(0)?, t(1)?, t(2)?, t(3)?, r.get::<_, Option<i64>>(4)?.map(money).unwrap_or_default(), t(5)?, t(6)?, t(7)?, t(8)?, t(9)?];
                o.push_str(&line.iter().map(|v| csv(v)).collect::<Vec<_>>().join(","));
                o.push_str("\r\n");
            }
        }
        // Open in a spreadsheet right now? It is written next time.
        if intake::write_atomic(&self.root.join(INDEX), o.as_bytes()).is_err() {
            self.touch();
        }
        let dir = self.root.join(OWN);
        std::fs::create_dir_all(&dir)?;
        let tmp = dir.join("catalogue.new");
        let _ = std::fs::remove_file(&tmp);
        self.c().execute("VACUUM main INTO ?1", [tmp.to_string_lossy()])?;
        std::fs::rename(&tmp, dir.join("catalogue.db"))?;
        Ok(())
    }

    fn walk(&self, dir: &Path, out: &mut Vec<PathBuf>) {
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let p = e.path();
            let name = e.file_name().to_string_lossy().to_string();
            if e.file_type().is_ok_and(|t| t.is_dir()) {
                if name != OWN {
                    self.walk(&p, out);
                }
            } else if DOCUMENTS.contains(&ext_of(&name).as_str()) && !name.starts_with(intake::PARTIAL) {
                out.push(p);
            }
        }
    }

    /// Compare every file with the fingerprint taken when it arrived.
    pub fn verify(&self, stop: &AtomicBool, mut step: impl FnMut(usize, usize)) -> Res<Report> {
        let mut rep = Report::default();
        // Locked files are checked in their encrypted form, so no passphrase is needed.
        let list: Vec<(i64, String, String, bool)> = {
            let c = self.c();
            let mut s = c.prepare("SELECT id, path, sha256, 0 FROM main.docs UNION ALL SELECT doc, path, sha256, 1 FROM sealed ORDER BY 1")?;
            s.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?.collect::<Result<_, _>>()?
        };
        let (mut held, mut lost): (std::collections::HashSet<PathBuf>, Vec<(i64, String, String)>) = Default::default();
        for (i, (id, path, sha, _)) in list.iter().enumerate() {
            step(i, list.len());
            let p = self.root.join(path);
            held.insert(p.clone());
            rep.checked += 1;
            match intake::hash_file(&p, stop) {
                Ok((h, _)) if h == *sha => rep.good += 1,
                Ok(_) => rep.altered.push(Problem { id: *id, path: path.clone() }),
                Err(e) if e.code == "cancelled" => return Err(e),
                Err(e) if e.code == "not_found" => lost.push((*id, path.clone(), sha.clone())),
                Err(e) => return Err(e),
            }
        }
        let c = self.c();
        let copies: Vec<String> = c.prepare("SELECT copy FROM main.docs WHERE copy != '' UNION ALL SELECT path FROM keeps")?.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
        drop(c);
        held.extend(copies.into_iter().map(|p| self.root.join(p)));
        let mut files = Vec::new();
        self.walk(&self.root, &mut files);
        files.retain(|f| !held.contains(f) && !held.contains(&self.root.join(self.relative(f))));
        let mut by_hash: HashMap<String, PathBuf> = HashMap::new();
        if !lost.is_empty() {
            for f in &files {
                by_hash.insert(intake::hash_file(f, stop)?.0, f.clone());
            }
        }
        for (id, path, sha) in lost {
            match by_hash.get(&sha) {
                Some(f) => {
                    let rel = self.relative(f);
                    files.retain(|x| x != f);
                    intake::protect(f);
                    let c = self.c();
                    c.execute(&format!("UPDATE {}.docs SET path = ?2 WHERE id = ?1", db::home(&c, id)?), params![id, rel])?;
                    rep.found_again.push(rel);
                    rep.good += 1;
                }
                None => rep.missing.push(Problem { id, path }),
            }
        }
        rep.strays = files.iter().map(|f| self.relative(f)).collect();
        self.set_setting("verified", &format!("{} {} {}", today(), rep.good, rep.checked))?;
        Ok(rep)
    }

    /// Bring files somebody put into the archive folders by hand into the inbox.
    pub fn adopt(&self, rel: &[String]) -> Res<usize> {
        let mut n = 0;
        for r in rel {
            let p = self.root.join(r);
            // The list comes back from the interface, so check it again.
            if r.split(['/', '\\']).any(|s| s == "..") || !p.starts_with(&self.root) || !p.is_file() || !DOCUMENTS.contains(&ext_of(r).as_str()) {
                continue;
            }
            let data = std::fs::read(&p)?;
            if let super::archive::Added::New { .. } = self.add_bytes(&data, &p.file_name().unwrap_or_default().to_string_lossy(), &Origin { kind: "found", path: Some(p.to_string_lossy().into()), ..Default::default() })? {
                n += 1;
            }
            // Its contents are now in the inbox, checked. The loose file goes to the Recycle Bin.
            intake::release(&p);
            if let Err(e) = trash::delete(&p) {
                tracing::warn!(%e, "stray left in place");
            }
        }
        Ok(n)
    }

    /// Every document in ordinary folders, wherever the person wants them.
    pub fn export_all(&self, to: &Path, stop: &AtomicBool, mut step: impl FnMut(usize, usize)) -> Res<usize> {
        if to.starts_with(&self.root) {
            return Err(AppError::new("inside", "That folder is inside your archive.", "Choose a folder somewhere else, such as a USB drive."));
        }
        self.touch();
        self.write_index()?;
        let ids: Vec<(i64, String)> = self.c().prepare("SELECT id, path FROM v_docs WHERE state != 'discarded'")?.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
        let base = to.join(format!("Filewren {}", today()));
        for (i, (id, path)) in ids.iter().enumerate() {
            if stop.load(Ordering::Relaxed) {
                return Err(AppError::cancelled());
            }
            step(i, ids.len());
            let rel = Path::new(path);
            let dir = base.join(rel.parent().unwrap_or(Path::new(INBOX)));
            let t = intake::take_bytes(&self.bytes(*id)?, &dir, &stem_of(path), &if ext_of(path) == "age" { self.c().query_row("SELECT ext FROM v_docs WHERE id = ?1", [id], |r| r.get::<_, String>(0))? } else { ext_of(path) })?;
            intake::release(&t.path);
        }
        std::fs::create_dir_all(&base)?;
        if self.root.join(INDEX).exists() {
            std::fs::copy(self.root.join(INDEX), base.join(INDEX))?;
        }
        Ok(ids.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cells_are_quoted_and_cannot_run_formulas() {
        assert_eq!(csv("Kettle, Pot & Co"), "\"Kettle, Pot & Co\"");
        assert_eq!(csv("=HYPERLINK(1)"), "'=HYPERLINK(1)");
        assert_eq!(csv("-12.50"), "-12.50");
        assert_eq!(csv("say \"hi\""), "\"say \"\"hi\"\"\"");
        assert_eq!(money(-8420), "-84.20");
        assert_eq!(money(5), "0.05");
    }
}
