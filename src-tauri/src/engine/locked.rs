// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum
//! Drawers with a passphrase.
use super::archive::{Archive, INBOX};
use crate::core::{intake, seal};
use crate::db;
use crate::error::{AppError, Res};
use rusqlite::{OptionalExtension, params};
use serde_json::Value;
use std::sync::Arc;

const KEY_FILE: &str = "drawer key.age";
const HELP_FILE: &str = "How to open this drawer without Filewren.txt";
const LIST_FILE: &str = "list of documents.csv.age";

const HELP: &str = "This drawer was locked by Filewren.\r\n\r\nEvery document in it is a separate file in the open \"age\" format, so you do not need Filewren to read them.\r\n\r\n1. Get the free age program, version 1.3 or later: https://age-encryption.org\r\n2. Turn the drawer key into a normal key file. It asks for your passphrase:\r\n     age -d -o key.txt \"drawer key.age\"\r\n3. See which file is which:\r\n     age -d -i key.txt -o list.csv \"list of documents.csv.age\"\r\n4. Open a document:\r\n     age -d -i key.txt -o letter.pdf 3f9a0c....age\r\n5. Delete key.txt afterwards.\r\n\r\nWithout the passphrase nobody can open these files. That includes the makers of Filewren.\r\nKeep \"drawer key.age\" with the documents. They cannot be opened without it.\r\n";

impl Archive {
    /// Give a drawer a passphrase and encrypt what is in it. Stops at the first problem; what is done stays readable either way.
    pub fn lock_new(&self, drawer: i64, passphrase: &str, mut step: impl FnMut(usize, usize) -> Res<()>) -> Res<()> {
        let folder: String = {
            let c = self.c();
            let (f, has): (String, bool) = c.query_row("SELECT folder, recipient IS NOT NULL FROM drawers WHERE id = ?1", [drawer], |r| Ok((r.get(0)?, r.get(1)?)))?;
            if has {
                return Err(AppError::new("has_lock", "This drawer already has a passphrase.", "Use “Change passphrase” instead."));
            }
            f
        };
        let k = seal::create(passphrase)?;
        // Prove the key works before anything depends on it.
        let again = seal::unlock(&k.locked, passphrase)?;
        if seal::decrypt(&again, &seal::encrypt(&k.recipient, b"filewren")?)? != b"filewren" {
            return Err(AppError::internal("new key does not open its own lock"));
        }
        let dir = self.root.join(&folder);
        std::fs::create_dir_all(&dir)?;
        intake::write_atomic(&dir.join(KEY_FILE), &k.locked)?;
        intake::write_atomic(&dir.join(HELP_FILE), HELP.as_bytes())?;
        let ids: Vec<i64> = {
            let c = self.c();
            c.execute("UPDATE drawers SET recipient = ?2, key = ?3 WHERE id = ?1", params![drawer, k.recipient, k.locked])?;
            // Its rules would name senders in plain text.
            c.execute("DELETE FROM rules WHERE target = 'drawer' AND value = ?1", [drawer.to_string()])?;
            c.prepare("SELECT id FROM main.docs WHERE drawer = ?1 AND state = 'filed'")?.query_map([drawer], |r| r.get(0))?.collect::<Result<_, _>>()?
        };
        self.keys.lock().unwrap_or_else(|e| e.into_inner()).insert(drawer, Arc::new(k.open));
        for (i, id) in ids.iter().enumerate() {
            step(i, ids.len())?;
            self.change_lock(*id, drawer, false, true)?;
        }
        self.write_list(drawer)?;
        self.touch();
        Ok(())
    }

    pub fn unlock(&self, drawer: i64, passphrase: &str) -> Res<usize> {
        let (key, folder): (Vec<u8>, String) = self.c().query_row("SELECT key, folder FROM drawers WHERE id = ?1 AND key IS NOT NULL", [drawer], |r| Ok((r.get(0)?, r.get(1)?))).optional()?.ok_or_else(|| AppError::new("no_lock", "This drawer has no passphrase.", "It is already open."))?;
        let id = match seal::unlock(&key, passphrase) {
            Err(e) if e.code == "key" => seal::unlock(&std::fs::read(self.root.join(folder).join(KEY_FILE))?, passphrase)?,
            r => r?,
        };
        let c = self.c();
        let sealed: Vec<(i64, Vec<u8>)> = c.prepare("SELECT doc, record FROM sealed WHERE drawer = ?1")?.query_map([drawer], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
        let t = c.unchecked_transaction()?;
        for (doc, rec) in &sealed {
            let v: Value = serde_json::from_slice(&seal::decrypt(&id, rec)?)?;
            db::load_doc(&t, "vault", *doc, &v)?;
            // The drawer may have been renamed while it was locked.
            t.execute("UPDATE vault.docs SET path = (SELECT path FROM main.sealed WHERE doc = ?1) WHERE id = ?1", [doc])?;
        }
        t.commit()?;
        self.keys.lock().unwrap_or_else(|e| e.into_inner()).insert(drawer, Arc::new(id));
        Ok(sealed.len())
    }

    /// Close a drawer again: its key and texts leave memory.
    pub fn relock(&self, drawer: i64) -> Res<()> {
        let c = self.c();
        let ids: Vec<i64> = c.prepare("SELECT id FROM vault.docs WHERE drawer = ?1")?.query_map([drawer], |r| r.get(0))?.collect::<Result<_, _>>()?;
        for id in &ids {
            db::delete_doc(&c, "vault", *id)?;
        }
        self.keys.lock().unwrap_or_else(|e| e.into_inner()).remove(&drawer);
        self.undo.lock().unwrap_or_else(|e| e.into_inner()).clear();
        Ok(())
    }

    pub fn change_passphrase(&self, drawer: i64, old: &str, new: &str) -> Res<()> {
        seal::check_passphrase(new)?;
        let (key, folder): (Vec<u8>, String) = self.c().query_row("SELECT key, folder FROM drawers WHERE id = ?1", [drawer], |r| Ok((r.get(0)?, r.get(1)?)))?;
        let id = seal::unlock(&key, old)?;
        let fresh = seal::lock_key(&id, new)?;
        seal::unlock(&fresh, new)?;
        intake::write_atomic(&self.root.join(folder).join(KEY_FILE), &fresh)?;
        self.c().execute("UPDATE drawers SET key = ?2 WHERE id = ?1", params![drawer, fresh])?;
        self.touch();
        Ok(())
    }

    /// Take the lock off: every document becomes an ordinary file again.
    pub fn remove_lock(&self, drawer: i64, mut step: impl FnMut(usize, usize) -> Res<()>) -> Res<()> {
        self.key(drawer)?;
        let ids: Vec<i64> = self.c().prepare("SELECT doc FROM sealed WHERE drawer = ?1")?.query_map([drawer], |r| r.get(0))?.collect::<Result<_, _>>()?;
        for (i, id) in ids.iter().enumerate() {
            step(i, ids.len())?;
            self.change_lock(*id, drawer, true, false)?;
        }
        let c = self.c();
        let left: i64 = c.query_row("SELECT count(*) FROM sealed WHERE drawer = ?1", [drawer], |r| r.get(0))?;
        if left > 0 {
            return Err(AppError::internal("documents still locked"));
        }
        let folder: String = c.query_row("SELECT folder FROM drawers WHERE id = ?1", [drawer], |r| r.get(0))?;
        c.execute("UPDATE drawers SET recipient = NULL, key = NULL WHERE id = ?1", [drawer])?;
        self.keys.lock().unwrap_or_else(|e| e.into_inner()).remove(&drawer);
        for f in [KEY_FILE, HELP_FILE, LIST_FILE] {
            let _ = std::fs::remove_file(self.root.join(&folder).join(f));
        }
        self.touch();
        Ok(())
    }

    /// Move a document between plain and locked storage. The new form is proven readable before the old one goes.
    pub(super) fn change_lock(&self, id: i64, drawer: i64, from_locked: bool, to_locked: bool) -> Res<()> {
        let old = self.path_of(id)?;
        let data = self.bytes(id)?;
        let (sha, folder): (String, String) = {
            let c = self.c();
            (c.query_row("SELECT sha256 FROM v_docs WHERE id = ?1", [id], |r| r.get(0))?, c.query_row("SELECT folder FROM drawers WHERE id = ?1", [drawer], |r| r.get(0))?)
        };
        if intake::hash_bytes(&data) != sha {
            return Err(AppError::new("altered", "This file is no longer the one that was filed.", "Run “Check the archive” in Settings. Nothing was changed."));
        }
        if to_locked {
            let recipient: String = self.c().query_row("SELECT recipient FROM drawers WHERE id = ?1", [drawer], |r| r.get(0))?;
            let key = self.key(drawer)?;
            let name = intake::hex(&rand::random::<[u8; 10]>());
            let t = intake::take_bytes(&seal::encrypt(&recipient, &data)?, &self.root.join(&folder), &name, "age")?;
            let back = std::fs::read(&t.path).map_err(AppError::from).and_then(|b| seal::decrypt(&key, &b));
            if !back.is_ok_and(|b| intake::hash_bytes(&b) == sha) {
                intake::release(&t.path);
                let _ = std::fs::remove_file(&t.path);
                return Err(AppError::new("seal", "The encrypted copy could not be read back.", "The document stays where it was. Check the disk for errors."));
            }
            let rel = self.relative(&t.path);
            {
                let c = self.c();
                let s = db::home(&c, id)?;
                self.drop_copy(&c, id)?;
                let tx = c.unchecked_transaction()?;
                tx.execute(&format!("UPDATE {s}.docs SET path = ?2, drawer = ?3 WHERE id = ?1"), params![id, rel, drawer])?;
                let v = db::dump_doc(&tx, id, true)?;
                let rec = seal::encrypt(&recipient, &serde_json::to_vec(&v)?)?;
                db::delete_doc(&tx, s, id)?;
                tx.execute("DELETE FROM events WHERE doc = ?1", [id])?;
                tx.execute("INSERT OR REPLACE INTO sealed (doc, drawer, path, sha256, record) VALUES (?1, ?2, ?3, ?4, ?5)", params![id, drawer, rel, t.sha256, rec])?;
                db::load_doc(&tx, "vault", id, &v)?;
                tx.commit()?;
                // Older pages of the write-ahead log could still hold the text.
                let _ = c.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()));
            }
        } else if from_locked {
            let t = intake::take_bytes(&data, &self.root.join(INBOX), &format!("unlocked {id}"), &self.c().query_row("SELECT ext FROM vault.docs WHERE id = ?1", [id], |r| r.get::<_, String>(0))?)?;
            if t.sha256 != sha {
                return Err(AppError::internal("unsealed copy differs"));
            }
            let c = self.c();
            let tx = c.unchecked_transaction()?;
            tx.execute("UPDATE vault.docs SET path = ?2, drawer = ?3 WHERE id = ?1", params![id, self.relative(&t.path), drawer])?;
            let v = db::dump_doc(&tx, id, true)?;
            db::delete_doc(&tx, "vault", id)?;
            db::load_doc(&tx, "main", id, &v)?;
            tx.execute("DELETE FROM sealed WHERE doc = ?1", [id])?;
            tx.commit()?;
        }
        // The other form is complete and written down. Now the old file may go.
        intake::release(&old);
        std::fs::remove_file(&old).map_err(|_| AppError::new("busy", "The document was moved, but the old file is in use and could not be removed.", format!("Close it, then delete it yourself: {}", old.display())))?;
        if !to_locked {
            self.settle(id)?;
        }
        let drawers: Vec<i64> = self.c().prepare("SELECT id FROM drawers WHERE recipient IS NOT NULL")?.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
        for d in drawers {
            if self.keys.lock().unwrap_or_else(|e| e.into_inner()).contains_key(&d) {
                self.write_list(d)?;
            }
        }
        Ok(())
    }

    /// Save changed details of an open, locked document in their encrypted form.
    pub(super) fn reseal(&self, id: i64) -> Res<()> {
        let c = self.c();
        if db::home(&c, id)? != "vault" {
            return Ok(());
        }
        let recipient: String = c.query_row("SELECT d.recipient FROM sealed s JOIN drawers d ON d.id = s.drawer WHERE s.doc = ?1", [id], |r| r.get(0))?;
        let v = db::dump_doc(&c, id, true)?;
        c.execute("UPDATE sealed SET record = ?2 WHERE doc = ?1", params![id, seal::encrypt(&recipient, &serde_json::to_vec(&v)?)?])?;
        Ok(())
    }

    /// An encrypted list of what is what, for opening the drawer without Filewren.
    fn write_list(&self, drawer: i64) -> Res<()> {
        let c = self.c();
        let (folder, recipient): (String, String) = c.query_row("SELECT folder, recipient FROM drawers WHERE id = ?1", [drawer], |r| Ok((r.get(0)?, r.get(1)?)))?;
        let mut csv = String::from("\u{feff}file,ending,date,sender,type,title,sha256\r\n");
        let mut s = c.prepare("SELECT path, ext, date, sender, kind, title, sha256 FROM vault.docs WHERE drawer = ?1 ORDER BY date")?;
        let rows = s.query_map([drawer], |r| (0..7).map(|i| r.get::<_, Option<String>>(i)).collect::<Result<Vec<_>, _>>())?.collect::<Result<Vec<_>, _>>()?;
        for r in rows {
            csv.push_str(&r.iter().map(|v| super::files::csv(v.as_deref().unwrap_or(""))).collect::<Vec<_>>().join(","));
            csv.push_str("\r\n");
        }
        intake::write_atomic(&self.root.join(folder).join(LIST_FILE), &seal::encrypt(&recipient, csv.as_bytes())?)
    }
}
