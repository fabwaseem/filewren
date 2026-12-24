// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum
//! What the interface shows: search results, one document in full, reminders, counts.
use super::archive::{Archive, today};
use crate::core::extract::Facts;
use crate::core::parse;
use crate::core::query::{self, Query};
use crate::core::retention;
use crate::core::text::{self, Snippet};
use crate::db::{self, PAGE_ROOM};
use crate::error::{AppError, Res};
use rusqlite::types::Value as Sql;
use rusqlite::{OptionalExtension, Row, params};
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DocRow {
    pub id: i64,
    pub state: String,
    pub name: String,
    pub ext: String,
    pub source_name: String,
    pub source_kind: String,
    pub date: Option<String>,
    pub sender: Option<String>,
    pub kind: Option<String>,
    pub title: Option<String>,
    pub amount: Option<i64>,
    pub currency: Option<String>,
    pub drawer: Option<i64>,
    pub tags: Vec<String>,
    pub pages: i64,
    pub first_page: i64,
    pub reading: String,
    pub added: i64,
    pub filed: Option<i64>,
    pub locked: bool,
    pub checked: bool,
    /// Filed by itself, by a rule for its sender.
    pub by_itself: bool,
    /// How sure the least sure of date, sender and type is. 1 once checked.
    pub sure: f32,
    pub rev: i64,
    pub snippet: Option<Snippet>,
    /// Page of the snippet.
    pub hit: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PageInfo {
    pub n: i64,
    pub rotation: i64,
    pub skew: f64,
    pub blank: bool,
    pub hidden: bool,
    pub scanned: bool,
    pub conf: Option<i64>,
    pub words: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReminderRow {
    pub id: i64,
    pub doc: i64,
    pub kind: String,
    pub date: String,
    pub lead: i64,
    pub note: String,
    pub done: Option<i64>,
    pub sender: Option<String>,
    pub doc_kind: Option<String>,
    pub name: String,
    pub amount: Option<i64>,
    pub currency: Option<String>,
    pub state: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Keep {
    pub id: i64,
    pub what: String,
    pub name: String,
    pub path: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Hint {
    pub text: String,
    pub until: Option<String>,
    pub source: String,
    pub url: String,
    pub checked: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Detail {
    pub row: DocRow,
    pub facts: Facts,
    pub notes: String,
    pub path: String,
    pub source_path: Option<String>,
    pub sha256: String,
    pub bytes: i64,
    pub read_error: Option<String>,
    pub languages: Option<String>,
    pub page_list: Vec<PageInfo>,
    pub reminders: Vec<ReminderRow>,
    pub keep: Option<Keep>,
    pub events: Vec<(i64, String)>,
    pub retention: Option<Hint>,
    pub bundles: Vec<(i64, String)>,
    /// Documents with the same sender, date and amount.
    pub twins: Vec<(i64, String)>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Found {
    pub ids: Vec<i64>,
    /// Sum per currency, for lists of bills.
    pub sums: Vec<(String, i64, i64)>,
    pub unknown: Vec<String>,
    /// Locked drawers that were not searched.
    pub closed: Vec<String>,
}

// Asks both databases by name: inside a subquery SQLite would read a whole `v_` view for every single row.
const ROW: &str = "d.id, d.state, d.path, d.ext, d.source_name, d.source_kind, d.date, d.sender, d.kind, d.title, d.amount, d.currency, d.drawer, d.pages, d.reading, d.added, d.filed, d.locked, d.facts, d.rev, (SELECT group_concat(tag, char(31)) FROM (SELECT tag FROM main.tags WHERE doc = d.id UNION ALL SELECT tag FROM vault.tags WHERE doc = d.id)), coalesce((SELECT min(n) FROM main.pages WHERE doc = d.id AND hidden = 0), (SELECT min(n) FROM vault.pages WHERE doc = d.id AND hidden = 0), 0)";

fn row(r: &Row) -> rusqlite::Result<DocRow> {
    let path: String = r.get(2)?;
    let facts: Facts = serde_json::from_str(&r.get::<_, String>(18)?).unwrap_or_default();
    let state: String = r.get(1)?;
    // Tags alone can be set while a paper waits; checking the slip covers the date, too.
    let checked = facts.checked.iter().any(|c| c == "date");
    let least = [facts.date.as_ref().map(|g| g.sure), facts.sender.as_ref().map(|g| g.sure), facts.kind.as_ref().map(|g| g.sure)].into_iter().map(|s| s.unwrap_or(0.0)).fold(1.0, f32::min);
    Ok(DocRow {
        id: r.get(0)?,
        state,
        name: path.rsplit('/').next().unwrap_or_default().to_string(),
        ext: r.get(3)?,
        source_name: r.get(4)?,
        source_kind: r.get(5)?,
        date: r.get(6)?,
        sender: r.get(7)?,
        kind: r.get(8)?,
        title: r.get(9)?,
        amount: r.get(10)?,
        currency: r.get(11)?,
        drawer: r.get(12)?,
        pages: r.get(13)?,
        reading: r.get(14)?,
        added: r.get(15)?,
        filed: r.get(16)?,
        locked: r.get(17)?,
        checked,
        by_itself: facts.by_itself && !checked,
        sure: if checked { 1.0 } else { least },
        rev: r.get(19)?,
        tags: r.get::<_, Option<String>>(20)?.map(|t| t.split('\u{1f}').map(String::from).collect()).unwrap_or_default(),
        first_page: r.get(21)?,
        snippet: None,
        hit: None,
    })
}

fn like(v: &str) -> String {
    format!("%{}%", v.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_"))
}

/// All positive words of a query, for highlighting.
pub fn terms(q: &str) -> Vec<Vec<String>> {
    query::parse_query(q).terms
}

impl Archive {
    fn conditions(&self, q: &Query, state: Option<&str>) -> (String, Vec<Sql>) {
        let mut w: Vec<String> = Vec::new();
        let mut a: Vec<Sql> = Vec::new();
        let mut any = |vals: &[String], a: &mut Vec<Sql>, one: &str| {
            if !vals.is_empty() {
                let mut parts = Vec::new();
                for v in vals {
                    a.push(Sql::Text(like(v)));
                    parts.push(one.replace('?', &format!("?{}", a.len())));
                }
                w.push(format!("({})", parts.join(" OR ")));
            }
        };
        any(&q.from, &mut a, "d.sender LIKE ? ESCAPE '\\'");
        any(&q.kind, &mut a, "d.kind LIKE ? ESCAPE '\\'");
        any(&q.drawer, &mut a, "d.drawer IN (SELECT id FROM drawers WHERE name LIKE ? ESCAPE '\\')");
        for t in &q.tag {
            a.push(Sql::Text(t.clone()));
            w.push(format!("d.id IN (SELECT doc FROM v_tags WHERE tag = ?{})", a.len()));
        }
        for (v, op) in [(&q.after, ">="), (&q.before, "<=")] {
            if let Some(v) = v {
                a.push(Sql::Text(v.clone()));
                w.push(format!("d.date {op} ?{}", a.len()));
            }
        }
        for (v, op) in [(q.min, ">="), (q.max, "<=")] {
            if let Some(v) = v {
                a.push(Sql::Integer(v));
                w.push(format!("d.amount {op} ?{}", a.len()));
            }
        }
        for (list, not) in [(&q.terms, ""), (&q.not, "NOT ")] {
            for t in list {
                a.push(Sql::Text(query::fts(t)));
                let n = a.len();
                w.push(format!(
                    "d.id {not}IN (SELECT rowid / {PAGE_ROOM} FROM main.fts_pages WHERE fts_pages MATCH ?{n} UNION SELECT rowid FROM main.fts_docs WHERE fts_docs MATCH ?{n} UNION SELECT rowid / {PAGE_ROOM} FROM vault.fts_pages WHERE fts_pages MATCH ?{n} UNION SELECT rowid FROM vault.fts_docs WHERE fts_docs MATCH ?{n})"
                ));
            }
        }
        let mut state = state.map(str::to_string);
        for i in &q.is {
            match i.as_str() {
                "unchecked" => w.push("instr(coalesce(json_extract(d.facts, '$.checked'), ''), '\"date\"') = 0".into()),
                "inbox" | "discarded" | "filed" => state = Some(i.clone()),
                "reminder" | "reminders" => w.push("d.id IN (SELECT doc FROM v_reminders WHERE done IS NULL)".into()),
                "locked" => w.push("d.locked = 1".into()),
                "self" => w.push("json_extract(d.facts, '$.byItself') = 1".into()),
                "scan" | "scanned" => w.push("d.id IN (SELECT doc FROM v_pages WHERE scanned = 1)".into()),
                "untagged" => w.push("d.id NOT IN (SELECT doc FROM v_tags)".into()),
                "expired" => {
                    a.push(Sql::Text(today()));
                    w.push(format!("d.id IN (SELECT doc FROM v_reminders WHERE done IS NULL AND date < ?{})", a.len()));
                }
                _ => {}
            }
        }
        match state.as_deref() {
            Some("any") => w.push("d.state != 'discarded'".into()),
            Some(s) => {
                a.push(Sql::Text(s.into()));
                w.push(format!("d.state = ?{}", a.len()));
            }
            None => w.push("d.state = 'filed'".into()),
        }
        (w.join(" AND "), a)
    }

    pub fn search(&self, text: &str, state: Option<&str>, sort: &str) -> Res<Found> {
        let mut q = query::parse_query(text);
        q.is.retain(|i| {
            let ok = ["unchecked", "inbox", "discarded", "filed", "reminder", "reminders", "locked", "self", "scan", "scanned", "untagged", "expired"].contains(&i.as_str());
            if !ok {
                q.unknown.push(format!("is:{i}"));
            }
            ok
        });
        let (w, mut a) = self.conditions(&q, state);
        let by = match sort {
            "added" => "d.added DESC, d.id DESC",
            "oldest" => "d.date IS NULL, d.date, d.id",
            "sender" => "d.sender IS NULL, d.sender COLLATE NOCASE, d.date DESC",
            "amount" => "d.amount IS NULL, d.amount DESC, d.date DESC",
            "arrival" => "d.id",
            _ => "d.date IS NULL, d.date DESC, d.id DESC",
        };
        let c = self.c();
        let mut found = Found { ids: vec![], sums: vec![], unknown: q.unknown.clone(), closed: vec![] };
        if sort == "best" && !q.terms.is_empty() {
            // Best page or detail line per document; details count for more.
            let all = q.terms.iter().map(|t| query::fts(t)).collect::<Vec<_>>().join(" OR ");
            a.push(Sql::Text(all));
            let n = a.len();
            let sql = format!(
                "WITH s(doc, r) AS (SELECT rowid / {PAGE_ROOM}, rank FROM main.fts_pages WHERE fts_pages MATCH ?{n} UNION ALL SELECT rowid, rank * 4 FROM main.fts_docs WHERE fts_docs MATCH ?{n} UNION ALL SELECT rowid / {PAGE_ROOM}, rank FROM vault.fts_pages WHERE fts_pages MATCH ?{n} UNION ALL SELECT rowid, rank * 4 FROM vault.fts_docs WHERE fts_docs MATCH ?{n}),
                 b(doc, r) AS (SELECT doc, min(r) FROM s GROUP BY doc)
                 SELECT d.id FROM v_docs d LEFT JOIN b ON b.doc = d.id WHERE {w} ORDER BY b.r, d.date DESC"
            );
            found.ids = c.prepare_cached(&sql)?.query_map(rusqlite::params_from_iter(a.iter()), |r| r.get(0))?.collect::<Result<_, _>>()?;
            a.pop();
        } else {
            found.ids = c.prepare_cached(&format!("SELECT d.id FROM v_docs d WHERE {w} ORDER BY {by}"))?.query_map(rusqlite::params_from_iter(a.iter()), |r| r.get(0))?.collect::<Result<_, _>>()?;
        }
        found.sums = c.prepare_cached(&format!("SELECT d.currency, sum(d.amount), count(*) FROM v_docs d WHERE {w} AND d.amount IS NOT NULL GROUP BY d.currency ORDER BY count(*) DESC"))?.query_map(rusqlite::params_from_iter(a.iter()), |r| Ok((r.get::<_, Option<String>>(0)?.unwrap_or_default(), r.get(1)?, r.get(2)?)))?.collect::<Result<_, _>>()?;
        drop(c);
        found.closed = self.drawers()?.into_iter().filter(|d| !d.open && d.count > 0).map(|d| d.name).collect();
        Ok(found)
    }

    /// Rows for the part of a list that is on screen.
    pub fn rows(&self, ids: &[i64], q: &str) -> Res<Vec<DocRow>> {
        let want = terms(q);
        let c = self.c();
        let mut s = c.prepare_cached(&format!("SELECT {ROW} FROM v_docs d WHERE d.id = ?1"))?;
        let mut out = Vec::new();
        for id in ids {
            let Some(mut r) = s.query_row([id], row).optional()? else { continue };
            if !want.is_empty() {
                // The page with the most of the words wins.
                let mut best: Option<(usize, i64, Vec<text::Word>, Vec<usize>)> = None;
                let any = want.iter().map(|t| query::fts(t)).collect::<Vec<_>>().join(" OR ");
                let home = if r.locked { "vault" } else { "main" };
                let pages: Vec<i64> = c.prepare_cached(&format!("SELECT rowid % {PAGE_ROOM} FROM {home}.fts_pages WHERE fts_pages MATCH ?1 AND rowid BETWEEN ?2 AND ?3 ORDER BY rowid LIMIT 12"))?.query_map(params![any, id * PAGE_ROOM, id * PAGE_ROOM + PAGE_ROOM - 1], |r| r.get(0))?.collect::<Result<_, _>>()?;
                for n in pages {
                    let (t, b): (String, Option<Vec<u8>>) = c.prepare_cached("SELECT text, boxes FROM v_pages WHERE doc = ?1 AND n = ?2")?.query_row([*id, n], |r| Ok((r.get(0)?, r.get(1)?)))?;
                    let w = text::unpack(&t, &b.unwrap_or_default());
                    let kinds = want.iter().filter(|t| !text::matches(&w, std::slice::from_ref(t)).is_empty()).count();
                    if best.as_ref().is_none_or(|b| kinds > b.0) {
                        let hits = text::matches(&w, &want);
                        best = Some((kinds, n, w, hits));
                    }
                }
                if let Some((_, n, w, hits)) = best {
                    r.snippet = text::snippet(&w, &hits, 26);
                    r.hit = Some(n);
                }
            }
            out.push(r);
        }
        Ok(out)
    }

    pub fn detail(&self, id: i64) -> Res<Detail> {
        let country = self.setting("country")?.unwrap_or_default();
        let c = self.c();
        let row = c.prepare_cached(&format!("SELECT {ROW} FROM v_docs d WHERE d.id = ?1"))?.query_row([id], row).optional()?.ok_or_else(AppError::missing)?;
        type Rest = (String, String, String, Option<String>, String, i64, Option<String>, Option<String>, Option<i64>);
        let (facts, notes, path, source_path, sha256, bytes, read_error, languages, keep): Rest = c
            .prepare_cached("SELECT facts, notes, path, source_path, sha256, bytes, read_error, languages, keep FROM v_docs WHERE id = ?1")?
            .query_row([id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?, r.get(8)?)))?;
        let page_list = c
            .prepare_cached("SELECT n, rotation, skew, blank, hidden, scanned, conf, coalesce(length(boxes), 0) / 9 FROM v_pages WHERE doc = ?1 ORDER BY n")?
            .query_map([id], |r| Ok(PageInfo { n: r.get(0)?, rotation: r.get(1)?, skew: r.get(2)?, blank: r.get(3)?, hidden: r.get(4)?, scanned: r.get(5)?, conf: r.get(6)?, words: r.get(7)? }))?
            .collect::<Result<_, _>>()?;
        let keep = match keep {
            Some(k) => c.query_row("SELECT id, what, name, path FROM keeps WHERE id = ?1", [k], |r| Ok(Keep { id: r.get(0)?, what: r.get(1)?, name: r.get(2)?, path: r.get(3)? })).optional()?,
            None => None,
        };
        let events = c.prepare_cached("SELECT at, what FROM events WHERE doc = ?1 ORDER BY id")?.query_map([id], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
        let bundles = c.prepare_cached("SELECT b.id, b.name FROM bundle_docs x JOIN bundles b ON b.id = x.bundle WHERE x.doc = ?1 ORDER BY b.name")?.query_map([id], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
        let twins = c.prepare_cached("SELECT b.id, b.path FROM v_docs a JOIN v_docs b ON b.id != a.id AND b.sender = a.sender AND b.date = a.date AND b.amount IS a.amount AND b.kind IS a.kind WHERE a.id = ?1 AND b.state != 'discarded' LIMIT 3")?.query_map([id], |r| Ok((r.get(0)?, r.get::<_, String>(1)?.rsplit('/').next().unwrap_or_default().to_string())))?.collect::<Result<_, _>>()?;
        let reminders = reminder_rows(&c, "r.doc = ?1", params![id])?;
        let retention = row.kind.as_deref().and_then(|k| retention::advice(&country, k)).map(|a| Hint { text: a.text.into(), until: row.date.as_deref().and_then(|d| retention::until(a, d)), source: a.source.into(), url: a.url.into(), checked: retention::CHECKED.into() });
        Ok(Detail { row, facts: serde_json::from_str(&facts).unwrap_or_default(), notes, path, source_path, sha256, bytes, read_error, languages, page_list, reminders, keep, events, retention, bundles, twins })
    }

    /// Boxes of the words that match, per page.
    pub fn marks(&self, id: i64, n: i64, q: &str) -> Res<Vec<[f32; 4]>> {
        let c = self.c();
        let Some((t, b)) = c.prepare_cached("SELECT text, boxes FROM v_pages WHERE doc = ?1 AND n = ?2")?.query_row([id, n], |r| Ok((r.get::<_, String>(0)?, r.get::<_, Option<Vec<u8>>>(1)?))).optional()? else { return Ok(vec![]) };
        let w = text::unpack(&t, &b.unwrap_or_default());
        Ok(text::matches(&w, &terms(q)).into_iter().map(|i| [w[i].x, w[i].y, w[i].w, w[i].h]).collect())
    }

    pub fn page_text(&self, id: i64, n: i64) -> Res<Vec<text::Word>> {
        let c = self.c();
        let r = c.prepare_cached("SELECT text, boxes FROM v_pages WHERE doc = ?1 AND n = ?2")?.query_row([id, n], |r| Ok((r.get::<_, String>(0)?, r.get::<_, Option<Vec<u8>>>(1)?))).optional()?;
        Ok(r.map(|(t, b)| text::unpack(&t, &b.unwrap_or_default())).unwrap_or_default())
    }

    // ---- Reminders ----

    pub fn reminders(&self, done: bool) -> Res<Vec<ReminderRow>> {
        reminder_rows(&self.c(), if done { "r.done IS NOT NULL AND d.state != 'discarded'" } else { "r.done IS NULL AND d.state = 'filed'" }, [])
    }

    pub fn reminder_done(&self, id: i64, locked_doc: i64, done: bool) -> Res<()> {
        {
            let c = self.c();
            let s = db::home(&c, locked_doc)?;
            c.execute(&format!("UPDATE {s}.reminders SET done = ?2 WHERE id = ?1 AND doc = ?3"), params![id, done.then(super::archive::now), locked_doc])?;
        }
        self.reseal(locked_doc)
    }

    pub fn reminder_move(&self, id: i64, doc: i64, date: &str) -> Res<()> {
        if parse::parse_iso(date).is_none() {
            return Err(AppError::new("date", format!("“{date}” is not a date."), "Type it like 2026-03-14."));
        }
        {
            let c = self.c();
            let s = db::home(&c, doc)?;
            c.execute(&format!("UPDATE {s}.reminders SET date = ?2, told = NULL WHERE id = ?1 AND doc = ?3"), params![id, date, doc])?;
        }
        self.reseal(doc)
    }

    /// Reminders that have come due and were not announced yet today.
    pub fn due(&self) -> Res<Vec<ReminderRow>> {
        let t = today();
        let c = self.c();
        let v = reminder_rows(&c, "r.done IS NULL AND r.locked = 0 AND d.state = 'filed' AND date(r.date, '-' || r.lead || ' days') <= ?1 AND coalesce(r.told, '') = ''", params![t])?;
        for r in &v {
            c.execute("UPDATE main.reminders SET told = ?2 WHERE id = ?1", params![r.id, t])?;
        }
        Ok(v)
    }

    // ---- For menus and suggestions while typing ----

    pub fn known(&self, what: &str) -> Res<Vec<(String, i64)>> {
        let sql = match what {
            "sender" => "SELECT sender, count(*) FROM v_docs WHERE sender IS NOT NULL AND state = 'filed' GROUP BY sender COLLATE NOCASE ORDER BY 2 DESC, 1 LIMIT 2000",
            "kind" => "SELECT kind, count(*) FROM v_docs WHERE kind IS NOT NULL AND state = 'filed' GROUP BY kind COLLATE NOCASE ORDER BY 2 DESC, 1 LIMIT 200",
            "tag" => "SELECT tag, count(*) FROM v_tags JOIN v_docs d ON d.id = doc WHERE d.state = 'filed' GROUP BY tag COLLATE NOCASE ORDER BY 2 DESC, 1 LIMIT 1000",
            "year" => "SELECT substr(date, 1, 4), count(*) FROM v_docs WHERE date IS NOT NULL AND state = 'filed' GROUP BY 1 ORDER BY 1 DESC",
            _ => return Err(AppError::internal("unknown list")),
        };
        let c = self.c();
        let mut s = c.prepare_cached(sql)?;
        Ok(s.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?)
    }

    pub fn searches(&self) -> Res<Vec<(i64, String, String)>> {
        let c = self.c();
        let mut s = c.prepare_cached("SELECT id, name, query FROM searches ORDER BY name COLLATE NOCASE")?;
        Ok(s.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<Result<_, _>>()?)
    }

    pub fn search_save(&self, name: &str, query: &str) -> Res<i64> {
        let name = name.trim();
        if name.is_empty() || query.trim().is_empty() {
            return Err(AppError::new("search_name", "A saved search needs a name and something to look for.", "Type both, then save."));
        }
        let c = self.c();
        c.execute("INSERT INTO searches (name, query) VALUES (?1, ?2)", params![name, query.trim()])?;
        Ok(c.last_insert_rowid())
    }

    pub fn search_delete(&self, id: i64) -> Res<()> {
        self.c().execute("DELETE FROM searches WHERE id = ?1", [id])?;
        Ok(())
    }

    /// Inbox, still being read, discarded, open reminders that are due.
    pub fn counts(&self) -> Res<[i64; 4]> {
        let c = self.c();
        Ok(c.prepare_cached("SELECT (SELECT count(*) FROM docs WHERE state = 'inbox'), (SELECT count(*) FROM docs WHERE state = 'inbox' AND reading IN ('waiting', 'reading')), (SELECT count(*) FROM v_docs WHERE state = 'discarded'), (SELECT count(*) FROM v_reminders r JOIN v_docs d ON d.id = r.doc WHERE r.done IS NULL AND d.state = 'filed' AND date(r.date, '-' || r.lead || ' days') <= ?1)")?.query_row([today()], |r| Ok([r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?]))?)
    }
}

fn reminder_rows(c: &rusqlite::Connection, w: &str, p: impl rusqlite::Params) -> Res<Vec<ReminderRow>> {
    let mut s = c.prepare_cached(&format!("SELECT r.id, r.doc, r.kind, r.date, r.lead, r.note, r.done, d.sender, d.kind, d.path, d.amount, d.currency, d.state FROM v_reminders r JOIN v_docs d ON d.id = r.doc WHERE {w} ORDER BY r.date, r.id"))?;
    Ok(s.query_map(p, |r| Ok(ReminderRow { id: r.get(0)?, doc: r.get(1)?, kind: r.get(2)?, date: r.get(3)?, lead: r.get(4)?, note: r.get(5)?, done: r.get(6)?, sender: r.get(7)?, doc_kind: r.get(8)?, name: r.get::<_, String>(9)?.rsplit('/').next().unwrap_or_default().to_string(), amount: r.get(10)?, currency: r.get(11)?, state: r.get(12)? }))?.collect::<Result<_, _>>()?)
}


#[cfg(test)]
mod tests {
    use super::*;

    /// One row must cost the same in an archive of ten papers and of ten thousand.
    #[test]
    fn a_row_never_reads_a_whole_table() {
        let c = crate::db::open(None).unwrap();
        let mut s = c.prepare(&format!("EXPLAIN QUERY PLAN SELECT {ROW} FROM v_docs d WHERE d.id = ?1")).unwrap();
        let plan: Vec<String> = s.query_map([1], |r| r.get(3)).unwrap().collect::<Result<_, _>>().unwrap();
        assert!(plan.iter().any(|p| p.contains("SEARCH main.pages")), "{plan:?}");
        for p in &plan {
            assert!(!["pages", "tags", "docs"].iter().any(|t| p.contains(&format!("SCAN main.{t}")) || p.contains(&format!("SCAN {t}"))), "{p}");
        }
    }
}
