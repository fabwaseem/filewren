// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum
//! The catalogue: one SQLite file per archive.
//!
//! Documents in ordinary drawers live in `main`. A locked drawer leaves only encrypted records in
//! `main.sealed`; while it is open, its documents are loaded into `vault`, a second database with the
//! same tables that exists in memory only. The `v_` views show both together.
use crate::error::{AppError, Res};
use base64::Engine;
use base64::engine::general_purpose::STANDARD as B64;
use rusqlite::types::{Value as Sql, ValueRef};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Map, Value};
use std::path::Path;

/// Tables that exist in both places. `{s}` is the database name.
const SHARED: &str = "
CREATE TABLE {s}.docs (
  id INTEGER PRIMARY KEY {auto},
  state TEXT NOT NULL,
  path TEXT NOT NULL,
  ext TEXT NOT NULL,
  source_name TEXT NOT NULL,
  source_path TEXT,
  source_kind TEXT NOT NULL,
  sha256 TEXT NOT NULL,
  bytes INTEGER NOT NULL,
  added INTEGER NOT NULL,
  filed INTEGER,
  date TEXT, sender TEXT, kind TEXT, title TEXT, amount INTEGER, currency TEXT,
  drawer INTEGER, notes TEXT NOT NULL DEFAULT '',
  facts TEXT NOT NULL DEFAULT '{}',
  pages INTEGER NOT NULL DEFAULT 0,
  reading TEXT NOT NULL DEFAULT 'waiting',
  read_error TEXT,
  languages TEXT,
  keep INTEGER,
  copy TEXT,
  moving_to TEXT,
  rev INTEGER NOT NULL DEFAULT 1
);
CREATE INDEX {s}.docs_sha ON docs(sha256);
CREATE INDEX {s}.docs_date ON docs(date);
CREATE INDEX {s}.docs_sender ON docs(sender);
CREATE INDEX {s}.docs_state ON docs(state);
CREATE TABLE {s}.pages (
  doc INTEGER NOT NULL, n INTEGER NOT NULL,
  rotation INTEGER NOT NULL DEFAULT 0, skew REAL NOT NULL DEFAULT 0,
  blank INTEGER NOT NULL DEFAULT 0, hidden INTEGER NOT NULL DEFAULT 0,
  scanned INTEGER NOT NULL DEFAULT 0, conf INTEGER, boxes BLOB, text TEXT NOT NULL DEFAULT '',
  fixed INTEGER NOT NULL DEFAULT 0, stale INTEGER NOT NULL DEFAULT 0,
  PRIMARY KEY (doc, n)
) WITHOUT ROWID;
CREATE TABLE {s}.tags (doc INTEGER NOT NULL, tag TEXT NOT NULL COLLATE NOCASE, PRIMARY KEY (doc, tag)) WITHOUT ROWID;
CREATE TABLE {s}.reminders (
  id INTEGER PRIMARY KEY {auto}, doc INTEGER NOT NULL, kind TEXT NOT NULL, date TEXT NOT NULL,
  lead INTEGER NOT NULL DEFAULT 7, note TEXT NOT NULL DEFAULT '', done INTEGER, told TEXT
);
CREATE INDEX {s}.reminders_doc ON reminders(doc);
CREATE VIRTUAL TABLE {s}.fts_pages USING fts5(body, tokenize = 'unicode61 remove_diacritics 0');
CREATE VIRTUAL TABLE {s}.fts_docs USING fts5(body, tokenize = 'unicode61 remove_diacritics 0');
INSERT INTO {s}.fts_pages(fts_pages, rank) VALUES ('secure-delete', 1);
INSERT INTO {s}.fts_docs(fts_docs, rank) VALUES ('secure-delete', 1);
";

const MAIN: &str = "
CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL) STRICT;
CREATE TABLE drawers (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, folder TEXT NOT NULL, sort INTEGER NOT NULL, recipient TEXT, key BLOB);
CREATE TABLE sealed (doc INTEGER PRIMARY KEY, drawer INTEGER NOT NULL, path TEXT NOT NULL, sha256 TEXT NOT NULL, record BLOB NOT NULL);
CREATE TABLE rules (
  id INTEGER PRIMARY KEY AUTOINCREMENT, field TEXT NOT NULL, op TEXT NOT NULL, phrase TEXT NOT NULL,
  target TEXT NOT NULL, value TEXT NOT NULL, origin TEXT NOT NULL, hits INTEGER NOT NULL DEFAULT 0, misses INTEGER NOT NULL DEFAULT 0,
  enabled INTEGER NOT NULL DEFAULT 1, created INTEGER NOT NULL
);
CREATE TABLE searches (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, query TEXT NOT NULL);
CREATE TABLE bundles (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, purpose TEXT NOT NULL, query TEXT NOT NULL DEFAULT '', note TEXT NOT NULL DEFAULT '', created INTEGER NOT NULL);
CREATE TABLE bundle_docs (bundle INTEGER NOT NULL, doc INTEGER NOT NULL, sort INTEGER NOT NULL, PRIMARY KEY (bundle, doc)) WITHOUT ROWID;
CREATE TABLE watched (id INTEGER PRIMARY KEY AUTOINCREMENT, path TEXT NOT NULL UNIQUE, after TEXT NOT NULL, enabled INTEGER NOT NULL DEFAULT 1, error TEXT);
CREATE TABLE seen (path TEXT PRIMARY KEY, bytes INTEGER NOT NULL, modified INTEGER NOT NULL) WITHOUT ROWID;
CREATE TABLE keeps (id INTEGER PRIMARY KEY AUTOINCREMENT, what TEXT NOT NULL, path TEXT NOT NULL, name TEXT NOT NULL, sha256 TEXT NOT NULL, added INTEGER NOT NULL, sender TEXT, date TEXT, subject TEXT);
CREATE TABLE events (id INTEGER PRIMARY KEY AUTOINCREMENT, doc INTEGER NOT NULL, at INTEGER NOT NULL, what TEXT NOT NULL);
CREATE INDEX events_doc ON events(doc);
";

const VIEWS: &str = "
CREATE TEMP VIEW v_docs AS SELECT *, 0 AS locked FROM main.docs UNION ALL SELECT *, 1 AS locked FROM vault.docs;
CREATE TEMP VIEW v_pages AS SELECT * FROM main.pages UNION ALL SELECT * FROM vault.pages;
CREATE TEMP VIEW v_tags AS SELECT * FROM main.tags UNION ALL SELECT * FROM vault.tags;
CREATE TEMP VIEW v_reminders AS SELECT *, 0 AS locked FROM main.reminders UNION ALL SELECT *, 1 AS locked FROM vault.reminders;
";

/// What the lookout was told. Only sealed keys, never names, so nothing here gives a locked drawer away.
const LOOKOUT: &str = "
CREATE TABLE minded (key TEXT PRIMARY KEY, what TEXT NOT NULL, until TEXT, at INTEGER NOT NULL) WITHOUT ROWID;
CREATE TABLE told (key TEXT PRIMARY KEY) WITHOUT ROWID;
CREATE TABLE bank_marks (key TEXT PRIMARY KEY, what TEXT NOT NULL, doc INTEGER) WITHOUT ROWID;
";

const MIGRATIONS: &[fn() -> String] = &[|| MAIN.to_string() + &shared("main"), || LOOKOUT.to_string()];

/// Pages per document in the text index: row number = document * this + page.
pub const PAGE_ROOM: i64 = 100_000;

fn shared(s: &str) -> String {
    SHARED.replace("{s}", s).replace("{auto}", if s == "main" { "AUTOINCREMENT" } else { "" })
}

pub fn open(path: Option<&Path>) -> Res<Connection> {
    let mut c = match path {
        Some(p) => Connection::open(p)?,
        None => Connection::open_in_memory()?,
    };
    c.busy_timeout(std::time::Duration::from_secs(5))?;
    c.pragma_update(None, "journal_mode", "WAL")?;
    c.pragma_update(None, "synchronous", "FULL")?;
    // What is deleted is overwritten, so a document moved to a locked drawer leaves no text behind.
    c.pragma_update(None, "secure_delete", "ON")?;
    c.pragma_update(None, "temp_store", "MEMORY")?;
    let v: usize = c.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))? as usize;
    if v > MIGRATIONS.len() {
        return Err(AppError::new("newer", "This archive was last used with a newer version of Filewren.", "Update Filewren to open it."));
    }
    for (i, m) in MIGRATIONS.iter().enumerate().skip(v) {
        let t = c.transaction()?;
        t.execute_batch(&m())?;
        t.pragma_update(None, "user_version", i as i64 + 1)?;
        t.commit()?;
    }
    c.execute_batch("ATTACH ':memory:' AS vault")?;
    c.execute_batch(&shared("vault"))?;
    c.execute_batch(VIEWS)?;
    c.set_prepared_statement_cache_capacity(128);
    Ok(c)
}

/// Which database holds this document.
pub fn home(c: &Connection, id: i64) -> Res<&'static str> {
    if c.prepare_cached("SELECT 1 FROM main.docs WHERE id = ?1")?.exists([id])? {
        return Ok("main");
    }
    if c.prepare_cached("SELECT 1 FROM vault.docs WHERE id = ?1")?.exists([id])? {
        return Ok("vault");
    }
    Err(AppError::missing())
}

pub fn setting(c: &Connection, key: &str) -> Res<Option<String>> {
    Ok(c.prepare_cached("SELECT value FROM settings WHERE key = ?1")?.query_row([key], |r| r.get(0)).optional()?)
}

pub fn set_setting(c: &Connection, key: &str, value: &str) -> Res<()> {
    c.execute("INSERT INTO settings VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = ?2", params![key, value])?;
    Ok(())
}

/// Rows as plain values, for sealing and for undo. Bytes become `{"b64": …}`.
pub fn dump(c: &Connection, sql: &str, id: i64) -> Res<Vec<Map<String, Value>>> {
    let mut s = c.prepare_cached(sql)?;
    let names: Vec<String> = s.column_names().map(String::from).collect();
    let mut rows = s.query([id])?;
    let mut out = Vec::new();
    while let Some(r) = rows.next()? {
        let mut m = Map::new();
        for (i, n) in names.iter().enumerate() {
            let v = match r.get_ref(i)? {
                ValueRef::Null => Value::Null,
                ValueRef::Integer(i) => i.into(),
                ValueRef::Real(f) => f.into(),
                ValueRef::Text(t) => String::from_utf8_lossy(t).into(),
                ValueRef::Blob(b) => serde_json::json!({ "b64": B64.encode(b) }),
            };
            m.insert(n.clone(), v);
        }
        out.push(m);
    }
    Ok(out)
}

pub fn put_back(c: &Connection, table: &str, rows: &[Map<String, Value>]) -> Res<()> {
    for m in rows {
        let cols: Vec<&str> = m.keys().map(String::as_str).collect();
        // Column names come from our own dumps; anything else is refused.
        if !cols.iter().all(|c| c.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')) {
            return Err(AppError::internal("column name"));
        }
        let marks: Vec<String> = (1..=cols.len()).map(|i| format!("?{i}")).collect();
        let vals: Vec<Sql> = m
            .values()
            .map(|v| match v {
                Value::Null => Sql::Null,
                Value::Bool(b) => Sql::Integer(i64::from(*b)),
                Value::Number(n) => n.as_i64().map(Sql::Integer).unwrap_or(Sql::Real(n.as_f64().unwrap_or(0.0))),
                Value::String(s) => Sql::Text(s.clone()),
                v => Sql::Blob(v.get("b64").and_then(Value::as_str).and_then(|s| B64.decode(s).ok()).unwrap_or_default()),
            })
            .collect();
        c.execute(&format!("INSERT OR REPLACE INTO {table} ({}) VALUES ({})", cols.join(","), marks.join(",")), rusqlite::params_from_iter(vals))?;
    }
    Ok(())
}

/// Everything about one document, ready to be sealed or restored.
pub fn dump_doc(c: &Connection, id: i64, with_text: bool) -> Res<Value> {
    let s = home(c, id)?;
    let mut v = serde_json::json!({
        "docs": dump(c, &format!("SELECT * FROM {s}.docs WHERE id = ?1"), id)?,
        "tags": dump(c, &format!("SELECT * FROM {s}.tags WHERE doc = ?1"), id)?,
        "reminders": dump(c, &format!("SELECT * FROM {s}.reminders WHERE doc = ?1"), id)?,
    });
    if with_text {
        v["pages"] = serde_json::to_value(dump(c, &format!("SELECT * FROM {s}.pages WHERE doc = ?1"), id)?)?;
    }
    Ok(v)
}

fn rows(v: &Value, k: &str) -> Vec<Map<String, Value>> {
    v.get(k).and_then(Value::as_array).into_iter().flatten().filter_map(|r| r.as_object().cloned()).collect()
}

/// Put a dumped document into `s`, replacing whatever is there under its number.
pub fn load_doc(c: &Connection, s: &str, id: i64, v: &Value) -> Res<()> {
    let text = v.get("pages").is_some();
    c.execute(&format!("DELETE FROM {s}.docs WHERE id = ?1"), [id])?;
    c.execute(&format!("DELETE FROM {s}.tags WHERE doc = ?1"), [id])?;
    c.execute(&format!("DELETE FROM {s}.reminders WHERE doc = ?1"), [id])?;
    for t in ["docs", "tags", "reminders"] {
        put_back(c, &format!("{s}.{t}"), &rows(v, t))?;
    }
    if text {
        c.execute(&format!("DELETE FROM {s}.pages WHERE doc = ?1"), [id])?;
        delete_text(c, s, id)?;
        put_back(c, &format!("{s}.pages"), &rows(v, "pages"))?;
        for p in rows(v, "pages") {
            index_page(c, s, id, p.get("n").and_then(Value::as_i64).unwrap_or(0), p.get("text").and_then(Value::as_str).unwrap_or(""))?;
        }
    }
    index_doc(c, s, id)
}

fn delete_text(c: &Connection, s: &str, id: i64) -> Res<()> {
    c.execute(&format!("DELETE FROM {s}.fts_pages WHERE rowid BETWEEN ?1 AND ?2"), [id * PAGE_ROOM, id * PAGE_ROOM + PAGE_ROOM - 1])?;
    Ok(())
}

pub fn delete_doc(c: &Connection, s: &str, id: i64) -> Res<()> {
    for (t, k) in [("docs", "id"), ("tags", "doc"), ("reminders", "doc"), ("pages", "doc"), ("fts_docs", "rowid")] {
        c.execute(&format!("DELETE FROM {s}.{t} WHERE {k} = ?1"), [id])?;
    }
    delete_text(c, s, id)
}

/// Refresh the index of one page. It holds the plain form of the text; the page itself keeps the original.
pub fn index_page(c: &Connection, s: &str, id: i64, n: i64, text: &str) -> Res<()> {
    let row = id * PAGE_ROOM + n;
    c.prepare_cached(&format!("DELETE FROM {s}.fts_pages WHERE rowid = ?1"))?.execute([row])?;
    if !text.is_empty() {
        c.prepare_cached(&format!("INSERT INTO {s}.fts_pages(rowid, body) VALUES (?1, ?2)"))?.execute(params![row, crate::core::text::plain(text)])?;
    }
    Ok(())
}

/// Refresh the searchable line of details: sender, kind, title, tags, notes, name.
pub fn index_doc(c: &Connection, s: &str, id: i64) -> Res<()> {
    let body: Option<String> = c
        .query_row(
            &format!("SELECT coalesce(sender,'') || char(10) || coalesce(kind,'') || char(10) || coalesce(title,'') || char(10) || notes || char(10) || source_name || char(10) || coalesce((SELECT group_concat(tag, char(10)) FROM {s}.tags WHERE doc = docs.id), '') FROM {s}.docs AS docs WHERE id = ?1"),
            [id],
            |r| r.get(0),
        )
        .optional()?;
    c.execute(&format!("DELETE FROM {s}.fts_docs WHERE rowid = ?1"), [id])?;
    if let Some(b) = body {
        c.execute(&format!("INSERT INTO {s}.fts_docs(rowid, body) VALUES (?1, ?2)"), params![id, crate::core::text::plain(&b)])?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_document_survives_a_trip_through_a_dump() {
        let c = open(None).unwrap();
        c.execute("INSERT INTO docs (state, path, ext, source_name, source_kind, sha256, bytes, added, sender, notes) VALUES ('filed','a.pdf','pdf','a.pdf','file','00',5,1,'Örtliche Bank','note')", []).unwrap();
        c.execute("INSERT INTO pages (doc, n, skew, boxes, text) VALUES (1, 0, 1.25, x'0102ff', 'Hello wörld')", []).unwrap();
        index_page(&c, "main", 1, 0, "Hello wörld").unwrap();
        c.execute("INSERT INTO tags VALUES (1, 'tax')", []).unwrap();
        let d = dump_doc(&c, 1, true).unwrap();
        delete_doc(&c, "main", 1).unwrap();
        assert_eq!(home(&c, 1).unwrap_err().code, "missing");
        load_doc(&c, "vault", 1, &d).unwrap();
        assert_eq!(home(&c, 1).unwrap(), "vault");
        assert_eq!(dump_doc(&c, 1, true).unwrap(), d);
        let n: i64 = c.query_row("SELECT count(*) FROM vault.fts_docs WHERE fts_docs MATCH 'ortliche'", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 1);
        let n: i64 = c.query_row("SELECT rowid FROM vault.fts_pages WHERE fts_pages MATCH 'world'", [], |r| r.get(0)).unwrap();
        assert_eq!(n, PAGE_ROOM);
        assert_eq!(c.query_row("SELECT locked FROM v_docs", [], |r| r.get::<_, i64>(0)).unwrap(), 1);
    }

    #[test]
    fn migrations_are_repeatable_and_newer_files_are_refused() {
        let t = tempfile::tempdir().unwrap();
        let p = t.path().join("a.db");
        set_setting(&open(Some(&p)).unwrap(), "k", "v").unwrap();
        let c = open(Some(&p)).unwrap();
        assert_eq!(setting(&c, "k").unwrap().as_deref(), Some("v"));
        c.pragma_update(None, "user_version", 99).unwrap();
        drop(c);
        assert_eq!(open(Some(&p)).unwrap_err().code, "newer");
    }
    #[test]
    fn an_archive_of_the_first_version_moves_up_with_its_papers() {
        let t = tempfile::tempdir().unwrap();
        let p = t.path().join("old.db");
        let c = Connection::open(&p).unwrap();
        c.execute_batch(&MIGRATIONS[0]()).unwrap();
        c.pragma_update(None, "user_version", 1).unwrap();
        c.execute_batch("INSERT INTO settings (key, value) VALUES ('address', 'here')").unwrap();
        drop(c);
        let c = open(Some(&p)).unwrap();
        assert_eq!(setting(&c, "address").unwrap().as_deref(), Some("here"));
        for t in ["minded", "told", "bank_marks"] {
            assert_eq!(c.query_row(&format!("SELECT count(*) FROM {t}"), [], |r| r.get::<_, i64>(0)).unwrap(), 0);
        }
        assert_eq!(c.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0)).unwrap() as usize, MIGRATIONS.len());
    }
}
