// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum
//! Papers that file themselves. Only from senders a person has said yes to, only when everything on the
//! slip was read clearly, and it stops at the first correction.
use super::archive::{Archive, Slip, now};
use crate::core::extract::Facts;
use crate::core::text::plain;
use crate::error::Res;
use rusqlite::{OptionalExtension, params};

/// Everything that is filled in must be at least this sure.
const SURE: f32 = 0.8;

impl Archive {
    /// After the third paper that needed no correction, ask whether it may file this sender by itself.
    pub(super) fn trust_offer(&self, id: i64, slip: &Slip) -> Res<Option<String>> {
        let Some(sender) = slip.sender.as_deref().map(str::trim).filter(|s| !s.is_empty()) else { return Ok(None) };
        let c = self.c();
        let facts: String = c.query_row("SELECT facts FROM main.docs WHERE id = ?1", [id], |r| r.get(0))?;
        let f: Facts = serde_json::from_str(&facts).unwrap_or_default();
        let text = |a: Option<&str>, b: Option<&str>| plain(a.unwrap_or("").trim()) == plain(b.unwrap_or("").trim());
        let right = text(f.sender.as_ref().map(|g| g.value.as_str()), Some(sender))
            && text(f.kind.as_ref().map(|g| g.value.as_str()), slip.kind.as_deref())
            && f.date.as_ref().map(|g| &g.value) == slip.date.as_ref()
            && f.amount.as_ref().map(|g| &g.value) == slip.amount.as_ref()
            && f.drawer.as_ref().map(|g| g.value) == slip.drawer;
        if !right || self.trusts(&c, sender)?.is_some() || c.prepare_cached("SELECT 1 FROM settings WHERE key = ?1")?.exists([format!("asked:{}", plain(sender))])? {
            return Ok(None);
        }
        let before: i64 = c.query_row("SELECT count(*) FROM main.docs WHERE state = 'filed' AND sender = ?1 AND id != ?2", params![sender, id], |r| r.get(0))?;
        Ok((before >= 2).then(|| sender.to_string()))
    }

    fn trusts(&self, c: &rusqlite::Connection, sender: &str) -> Res<Option<bool>> {
        Ok(c.prepare_cached("SELECT enabled FROM rules WHERE target = 'auto' AND lower(phrase) = lower(?1)")?.query_row([sender], |r| r.get(0)).optional()?)
    }

    /// Senders that file themselves, oldest first.
    pub fn trusted(&self) -> Res<Vec<String>> {
        Ok(self.c().prepare_cached("SELECT phrase FROM rules WHERE target = 'auto' AND enabled = 1 ORDER BY id")?.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?)
    }

    pub fn trust(&self, sender: &str, yes: bool) -> Res<()> {
        let c = self.c();
        // Asking once is enough. Rules has the switch for changing one's mind.
        crate::db::set_setting(&c, &format!("asked:{}", plain(sender)), "1")?;
        if !yes {
            return Ok(());
        }
        if c.execute("UPDATE rules SET enabled = 1, misses = 0 WHERE target = 'auto' AND lower(phrase) = lower(?1)", [sender])? == 0 {
            c.execute("INSERT INTO rules (field, op, phrase, target, value, origin, hits, created) VALUES ('sender', 'is', ?1, 'auto', '1', 'yours', 1, ?2)", params![sender.trim(), now()])?;
        }
        Ok(())
    }

    /// A correction to a paper that filed itself ends the trust.
    pub(super) fn trust_broken(&self, id: i64, slip: &Slip) -> Res<bool> {
        let c = self.c();
        let facts: String = c.query_row("SELECT facts FROM v_docs WHERE id = ?1", [id], |r| r.get(0))?;
        let f: Facts = serde_json::from_str(&facts).unwrap_or_default();
        let Some(s) = f.sender.as_ref().filter(|_| f.by_itself) else { return Ok(false) };
        let same = |a: Option<&str>, b: Option<&str>| plain(a.unwrap_or("")) == plain(b.unwrap_or(""));
        let right = same(Some(&s.value), slip.sender.as_deref()) && same(f.kind.as_ref().map(|g| g.value.as_str()), slip.kind.as_deref()) && f.date.as_ref().map(|g| &g.value) == slip.date.as_ref() && f.amount.as_ref().map(|g| &g.value) == slip.amount.as_ref();
        if right {
            return Ok(false);
        }
        Ok(c.execute("UPDATE rules SET enabled = 0, misses = misses + 1 WHERE target = 'auto' AND lower(phrase) = lower(?1)", [&s.value])? > 0)
    }

    /// File what may file itself. `skip` is the paper somebody is looking at.
    pub fn file_trusted(&self, skip: i64) -> Res<Vec<i64>> {
        let senders: Vec<String> = self.trusted()?;
        if senders.is_empty() {
            return Ok(vec![]);
        }
        let waiting: Vec<(i64, String)> = self
            .c()
            .prepare_cached("SELECT id, facts FROM main.docs WHERE state = 'inbox' AND reading = 'done' AND id != ?1 AND drawer IS NOT NULL AND drawer NOT IN (SELECT id FROM drawers WHERE recipient IS NOT NULL)")?
            .query_map([skip], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<Result<_, _>>()?;
        let mut ids = Vec::new();
        for (id, facts) in waiting {
            let f: Facts = serde_json::from_str(&facts).unwrap_or_default();
            let known = f.sender.as_ref().is_some_and(|g| g.sure >= SURE && senders.iter().any(|s| plain(s) == plain(&g.value)));
            let clear = f.date.as_ref().is_some_and(|g| g.sure >= SURE) && f.kind.as_ref().is_some_and(|g| g.sure >= SURE) && f.amount.as_ref().is_none_or(|g| g.sure >= SURE);
            // A usual place is not enough: the drawer has to come from a rule.
            let placed = f.drawer.as_ref().is_some_and(|g| g.rule.is_some());
            // The same paper scanned twice is for a person to decide.
            let twin = known && clear && self.c().prepare_cached("SELECT 1 FROM main.docs a JOIN main.docs b ON b.id != a.id AND b.sender = a.sender AND b.date = a.date AND b.amount IS a.amount AND b.state != 'discarded' WHERE a.id = ?1")?.exists([id])?;
            // Someone has begun to work on it.
            let touched = !f.checked.is_empty();
            if known && clear && placed && !twin && !touched {
                ids.push(id);
            }
        }
        if ids.is_empty() {
            return Ok(ids);
        }
        let u = self.before(if ids.len() == 1 { "Filing a paper by itself".to_string() } else { format!("Filing {} papers by themselves", ids.len()) }, &ids)?;
        for id in &ids {
            {
                let c = self.c();
                c.execute("UPDATE main.docs SET state = 'filed', filed = ?2, facts = json_set(facts, '$.byItself', json('true')) WHERE id = ?1 AND state = 'inbox'", params![id, now()])?;
                // Dates on it become reminders, as they would by hand.
                let facts: String = c.query_row("SELECT facts FROM main.docs WHERE id = ?1", [id], |r| r.get(0))?;
                let f: Facts = serde_json::from_str(&facts).unwrap_or_default();
                for r in f.reminders.iter().filter(|r| r.guess.sure >= 0.7) {
                    c.execute("INSERT INTO main.reminders (doc, kind, date, lead) VALUES (?1, ?2, ?3, ?4)", params![id, r.kind, r.guess.value, if r.kind == "payment" { 3 } else { 30 }])?;
                }
            }
            self.settle(*id)?;
            self.note(*id, "Filed by itself, as you allowed for this sender")?;
        }
        self.remember(u);
        self.touch();
        Ok(ids)
    }
}
