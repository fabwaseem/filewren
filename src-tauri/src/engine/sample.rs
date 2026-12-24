// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum
//! The invented papers for trying Filewren out. Every name, number and address in them is made up.
use super::archive::{Archive, Origin, ReminderIn, Slip, today};
use crate::core::parse;
use crate::error::Res;
use rusqlite::params;
use serde::Deserialize;
use std::path::Path;

#[derive(Deserialize)]
#[serde(default)]
#[derive(Default)]
struct Paper {
    file: String,
    /// Left out for papers that wait in the inbox.
    drawer: Option<String>,
    slip: Slip,
    /// Days from now, so the sample always has something coming up.
    remind: Vec<(String, i64, i64)>,
    days_ago: i64,
}

#[derive(Deserialize)]
struct Papers {
    papers: Vec<Paper>,
    searches: Vec<(String, String)>,
    rules: Vec<[String; 4]>,
    bundle: (String, String, String, Vec<String>),
}

impl Archive {
    pub fn fill_sample(&self, dir: &Path) -> Res<()> {
        let p: Papers = serde_json::from_slice(&std::fs::read(dir.join("papers.json"))?)?;
        let drawers = self.drawers()?;
        let t = parse::parse_iso(&today());
        let mut in_bundle = Vec::new();
        for (k, v) in [("country", "GB"), ("currency", "GBP"), ("languages", "eng,deu,fra"), ("learn", "0")] {
            self.set_setting(k, v)?;
        }
        for x in p.papers {
            let name = Path::new(&x.file).file_name().unwrap_or_default().to_string_lossy().to_string();
            let super::archive::Added::New { id, .. } = self.add_bytes(&std::fs::read(dir.join(&name))?, &name, &Origin { kind: "file", ..Default::default() })? else { continue };
            if let Some(d) = x.drawer {
                let mut s = x.slip;
                s.drawer = drawers.iter().find(|w| w.name == d).map(|w| w.id);
                s.reminders = x.remind.iter().filter_map(|(kind, days, lead)| Some(ReminderIn { kind: kind.clone(), date: parse::format_iso(parse::add_days(t?, *days)), lead: *lead, note: String::new() })).collect();
                self.file(id, &s)?;
            }
            self.c().execute("UPDATE docs SET added = added - ?2 * 86400, filed = filed - ?2 * 86400 WHERE id = ?1", params![id, x.days_ago])?;
            if p.bundle.3.contains(&name) {
                in_bundle.push(id);
            }
        }
        for (n, q) in p.searches {
            self.search_save(&n, &q)?;
        }
        for [field, phrase, target, value] in p.rules {
            let value = if target == "drawer" { drawers.iter().find(|w| w.name == value).map(|w| w.id.to_string()).unwrap_or(value) } else { value };
            self.rule_save(None, &field, &phrase, &target, &value)?;
        }
        self.set_setting("learn", "1")?;
        let b = self.bundle_save(None, &p.bundle.0, &p.bundle.1, &p.bundle.2, "")?;
        self.bundle_set(b, &in_bundle)?;
        self.undo.lock().unwrap_or_else(|e| e.into_inner()).clear();
        Ok(())
    }
}
