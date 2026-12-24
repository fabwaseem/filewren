// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum
//! Bundles: papers gathered for the tax adviser or an insurance claim, handed over as one PDF or a ZIP.
use super::archive::{Archive, now, today};
use super::files::{csv, money};
use super::render::Renderer;
use crate::core::{names, pdf};
use crate::error::{AppError, Res};
use rusqlite::params;
use serde::Serialize;
use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Bundle {
    pub id: i64,
    pub name: String,
    pub purpose: String,
    /// A search that suggests what belongs in it.
    pub query: String,
    pub note: String,
    pub docs: Vec<i64>,
    pub sums: Vec<(String, i64)>,
}

impl Archive {
    pub fn bundles(&self) -> Res<Vec<Bundle>> {
        let c = self.c();
        let mut v: Vec<Bundle> = c.prepare_cached("SELECT id, name, purpose, query, note FROM bundles ORDER BY created DESC, id DESC")?.query_map([], |r| Ok(Bundle { id: r.get(0)?, name: r.get(1)?, purpose: r.get(2)?, query: r.get(3)?, note: r.get(4)?, docs: vec![], sums: vec![] }))?.collect::<Result<_, _>>()?;
        for b in &mut v {
            b.docs = c.prepare_cached("SELECT x.doc FROM bundle_docs x JOIN v_docs d ON d.id = x.doc WHERE x.bundle = ?1 AND d.state != 'discarded' ORDER BY x.sort, d.date")?.query_map([b.id], |r| r.get(0))?.collect::<Result<_, _>>()?;
            b.sums = c.prepare_cached("SELECT coalesce(d.currency, ''), sum(d.amount) FROM bundle_docs x JOIN v_docs d ON d.id = x.doc WHERE x.bundle = ?1 AND d.state != 'discarded' AND d.amount IS NOT NULL GROUP BY 1")?.query_map([b.id], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
        }
        Ok(v)
    }

    pub fn bundle_save(&self, id: Option<i64>, name: &str, purpose: &str, query: &str, note: &str) -> Res<i64> {
        let name = name.trim();
        if name.is_empty() {
            return Err(AppError::new("bundle", "A bundle needs a name.", "Type one, such as “Tax 2026”."));
        }
        let c = self.c();
        Ok(match id {
            Some(i) => {
                c.execute("UPDATE bundles SET name = ?2, purpose = ?3, query = ?4, note = ?5 WHERE id = ?1", params![i, name, purpose, query, note])?;
                i
            }
            None => {
                c.execute("INSERT INTO bundles (name, purpose, query, note, created) VALUES (?1, ?2, ?3, ?4, ?5)", params![name, purpose, query, note, now()])?;
                c.last_insert_rowid()
            }
        })
    }

    pub fn bundle_delete(&self, id: i64) -> Res<()> {
        let c = self.c();
        c.execute("DELETE FROM bundle_docs WHERE bundle = ?1", [id])?;
        c.execute("DELETE FROM bundles WHERE id = ?1", [id])?;
        Ok(())
    }

    /// The whole list in its new order.
    pub fn bundle_set(&self, id: i64, docs: &[i64]) -> Res<()> {
        let c = self.c();
        let t = c.unchecked_transaction()?;
        t.execute("DELETE FROM bundle_docs WHERE bundle = ?1", [id])?;
        for (i, d) in docs.iter().enumerate() {
            t.execute("INSERT OR IGNORE INTO bundle_docs VALUES (?1, ?2, ?3)", params![id, d, i as i64])?;
        }
        t.commit()?;
        Ok(())
    }

    fn parts(&self, docs: &[i64]) -> Res<Vec<super::lists::DocRow>> {
        let rows = self.rows(docs, "")?;
        if rows.is_empty() {
            return Err(AppError::new("empty_bundle", "There are no documents in this bundle.", "Add some first."));
        }
        Ok(rows)
    }

    pub fn bundle_pdf(&self, title: &str, note: &str, docs: &[i64], r: &Renderer, stop: &AtomicBool, mut step: impl FnMut(usize, usize)) -> Res<Vec<u8>> {
        let rows = self.parts(docs)?;
        let mut sums: std::collections::BTreeMap<String, i64> = Default::default();
        let mut parts = Vec::new();
        for (i, d) in rows.iter().enumerate() {
            if stop.load(Ordering::Relaxed) {
                return Err(AppError::cancelled());
            }
            step(i, rows.len());
            if let (Some(a), Some(c)) = (d.amount, &d.currency) {
                *sums.entry(c.clone()).or_default() += a;
            }
            let what = [d.sender.as_deref(), d.kind.as_deref(), d.title.as_deref()].into_iter().flatten().collect::<Vec<_>>().join(", ");
            let pdf = self.searchable(d.id, r).map_err(|e| AppError::new(e.code, format!("“{}” could not be added. {}", d.name, e.message), format!("{} Or take it out of the bundle.", e.hint)))?;
            parts.push(pdf::Part { date: d.date.clone().unwrap_or_default(), name: if what.is_empty() { super::archive::stem_of(&d.name) } else { what }, amount: d.amount.map(|a| format!("{} {}", money(a), d.currency.as_deref().unwrap_or(""))).unwrap_or_default(), pdf, password: None });
        }
        pdf::bundle(&pdf::Cover { title: title.into(), note: note.into(), made: today(), totals: sums.iter().map(|(c, v)| format!("{} {c}", money(*v))).collect() }, parts, |_| if stop.load(Ordering::Relaxed) { Err(AppError::cancelled()) } else { Ok(()) })
    }

    /// Originals, numbered in order, with a list for a spreadsheet.
    pub fn bundle_zip(&self, docs: &[i64], stop: &AtomicBool, mut step: impl FnMut(usize, usize)) -> Res<Vec<u8>> {
        let rows = self.parts(docs)?;
        let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        let opt = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        let bad = |e: zip::result::ZipError| AppError::internal(e);
        let mut list = String::from("\u{feff}File,Date,Sender,Type,Title,Amount,Currency\r\n");
        for (i, d) in rows.iter().enumerate() {
            if stop.load(Ordering::Relaxed) {
                return Err(AppError::cancelled());
            }
            step(i, rows.len());
            let stem = if d.locked { names::document(&names::Parts { date: d.date.as_deref(), sender: d.sender.as_deref(), kind: d.kind.as_deref(), title: d.title.as_deref(), fallback: &d.source_name }) } else { super::archive::stem_of(&d.name) };
            let name = format!("{:03} {stem}.{}", i + 1, d.ext);
            z.start_file(&name, opt).map_err(bad)?;
            z.write_all(&self.bytes(d.id)?)?;
            let t = |v: &Option<String>| v.clone().unwrap_or_default();
            list.push_str(&[name, t(&d.date), t(&d.sender), t(&d.kind), t(&d.title), d.amount.map(money).unwrap_or_default(), t(&d.currency)].iter().map(|v| csv(v)).collect::<Vec<_>>().join(","));
            list.push_str("\r\n");
        }
        z.start_file("List of documents.csv", opt).map_err(bad)?;
        z.write_all(list.as_bytes())?;
        Ok(z.finish().map_err(bad)?.into_inner())
    }
}
