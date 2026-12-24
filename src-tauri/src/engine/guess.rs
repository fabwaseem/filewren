// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum
//! Turning a page's words into suggestions, and corrections into rules anybody can read.
use super::archive::{Archive, Learned, Slip, now, today};
use crate::core::extract::{self, Context, Facts, Guess};
use crate::core::text::{self, Word, plain};
use crate::db;
use crate::error::{AppError, Res};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Rule {
    pub id: i64,
    /// `text` or `sender`
    pub field: String,
    /// `contains` or `is`
    pub op: String,
    pub phrase: String,
    /// `sender`, `kind`, `drawer` or `tag`
    pub target: String,
    pub value: String,
    /// `learned` or `yours`
    pub origin: String,
    pub hits: i64,
    pub misses: i64,
    pub enabled: bool,
    pub created: i64,
    pub sure: f32,
    pub sentence: String,
}

/// Seeing something once is a hint; seeing it ten times is close to certain.
pub fn trust(hits: i64, misses: i64) -> f32 {
    0.55 + 0.42 * (hits as f32 / ((hits + misses) as f32 + 1.5))
}

fn rules(c: &Connection) -> Res<Vec<Rule>> {
    let mut s = c.prepare_cached("SELECT r.id, r.field, r.op, r.phrase, r.target, r.value, r.origin, r.hits, r.misses, r.enabled, r.created, (SELECT name FROM drawers WHERE r.target = 'drawer' AND id = CAST(r.value AS INTEGER)) FROM rules r ORDER BY r.id")?;
    let v = s
        .query_map([], |r| {
            let mut x = Rule { id: r.get(0)?, field: r.get(1)?, op: r.get(2)?, phrase: r.get(3)?, target: r.get(4)?, value: r.get(5)?, origin: r.get(6)?, hits: r.get(7)?, misses: r.get(8)?, enabled: r.get(9)?, created: r.get(10)?, sure: 0.0, sentence: String::new() };
            x.sure = trust(x.hits, x.misses);
            let drawer: Option<String> = r.get(11)?;
            x.sentence = sentence(&x, drawer.as_deref());
            Ok(x)
        })?
        .collect::<Result<_, _>>()?;
    Ok(v)
}

fn sentence(r: &Rule, drawer: Option<&str>) -> String {
    let what = match r.field.as_str() {
        "sender" => format!("Papers from {}", r.phrase),
        _ => format!("Papers that mention “{}”", r.phrase),
    };
    match r.target.as_str() {
        "sender" => format!("{what} come from {}.", r.value),
        "kind" => format!("{what} are of type {}.", r.value),
        "auto" => format!("{what} are filed without asking, if everything on them was read clearly."),
        "drawer" => format!("{what} go in {}.", drawer.unwrap_or("a drawer that was removed")),
        _ => format!("{what} get the tag “{}”.", r.value),
    }
}

/// The drawer a kind usually belongs in, if the person has kept a drawer of that name.
const USUAL: &[(&str, &str)] = &[("Bill", "Household"), ("Bank statement", "Money"), ("Tax notice", "Tax"), ("Insurance policy", "Insurance"), ("Payslip", "Work"), ("Medical letter", "Health"), ("Warranty", "Warranties"), ("Receipt", "Money"), ("Invoice", "Money")];

impl Archive {
    pub fn words(&self, id: i64) -> Res<Vec<Vec<Word>>> {
        let c = self.c();
        let mut s = c.prepare_cached("SELECT text, boxes, hidden FROM v_pages WHERE doc = ?1 ORDER BY n")?;
        let v = s.query_map([id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, Option<Vec<u8>>>(1)?.unwrap_or_default())))?.map(|r| r.map(|(t, b)| text::unpack(&t, &b))).collect::<Result<_, _>>()?;
        Ok(v)
    }

    pub fn senders(&self) -> Res<Vec<String>> {
        let c = self.c();
        let mut s = c.prepare_cached("SELECT sender FROM v_docs WHERE sender IS NOT NULL AND state = 'filed' GROUP BY sender ORDER BY count(*) DESC LIMIT 5000")?;
        Ok(s.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?)
    }

    /// Work out suggestions for a document that is still in the inbox.
    pub fn guess(&self, id: i64) -> Res<()> {
        let pages = self.words(id)?;
        let known = self.senders()?;
        let set = self.settings()?;
        let mine: Vec<String> = set.get("mine").map(|m| m.split('\n').map(str::trim).filter(|m| !m.is_empty()).map(String::from).collect()).unwrap_or_default();
        let day = today();
        let cx = Context { month_first: set.get("monthFirst").is_some_and(|v| v == "1"), currency: set.get("currency").map(String::as_str).unwrap_or("GBP"), today: &day, known: &known, mine: &mine };
        let mut f = extract::read(&pages, &cx);
        let c = self.c();
        let s = db::home(&c, id)?;
        let (state, keep, old): (String, Option<i64>, String) = c.query_row(&format!("SELECT state, keep, facts FROM {s}.docs WHERE id = ?1"), [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
        if state != "inbox" {
            return Ok(());
        }
        if let Some(k) = keep {
            self.add_from_email(&c, k, &mut f)?;
        }
        // Tags a person has put on while the paper was waiting stay.
        let own_tags = serde_json::from_str::<Facts>(&old).is_ok_and(|f| f.checked.iter().any(|c| c == "tags"));
        if own_tags {
            f.checked.push("tags".into());
        }
        let body: Vec<String> = pages.iter().map(|p| plain(&text::join(p)).replace('\n', " ")).collect();
        self.apply_rules(&c, &body, &mut f)?;
        if f.drawer.is_none()
            && let Some(k) = &f.kind
            && let Some((_, name)) = USUAL.iter().find(|u| u.0 == k.value)
            && let Some(d) = c.query_row("SELECT id FROM drawers WHERE name = ?1 AND recipient IS NULL", [name], |r| r.get::<_, i64>(0)).optional()?
        {
            f.drawer = Some(Guess { value: d, sure: 0.5 * k.sure + 0.1, why: format!("The usual place for a {}.", k.value.to_lowercase()), quote: None, page: None, at: None, rule: None });
        }
        let t = c.unchecked_transaction()?;
        t.execute(
            &format!("UPDATE {s}.docs SET date = ?2, sender = ?3, kind = ?4, title = ?5, amount = ?6, currency = ?7, drawer = ?8, facts = ?9 WHERE id = ?1"),
            params![id, f.date.as_ref().map(|g| &g.value), f.sender.as_ref().map(|g| &g.value), f.kind.as_ref().map(|g| &g.value), f.title.as_ref().map(|g| &g.value), f.amount.as_ref().map(|g| g.value.minor), f.amount.as_ref().map(|g| &g.value.currency), f.drawer.as_ref().map(|g| g.value), serde_json::to_string(&f)?],
        )?;
        if !own_tags {
            t.execute(&format!("DELETE FROM {s}.tags WHERE doc = ?1"), [id])?;
        }
        for g in f.tags.iter().filter(|g| !own_tags && g.sure >= 0.7) {
            t.execute(&format!("INSERT OR IGNORE INTO {s}.tags VALUES (?1, ?2)"), params![id, g.value])?;
        }
        db::index_doc(&t, s, id)?;
        t.commit()?;
        Ok(())
    }

    fn add_from_email(&self, c: &Connection, keep: i64, f: &mut Facts) -> Res<()> {
        let Some((sender, date, subject)) = c.query_row("SELECT sender, date, subject FROM keeps WHERE id = ?1 AND what = 'email'", [keep], |r| Ok((r.get::<_, Option<String>>(0)?, r.get::<_, Option<String>>(1)?, r.get::<_, Option<String>>(2)?))).optional()? else { return Ok(()) };
        let g = |v: String, sure: f32, why: String| Some(Guess { value: v, sure, why, quote: None, page: None, at: None, rule: None });
        if let Some(s) = sender.filter(|_| f.sender.as_ref().is_none_or(|x| x.sure < 0.6)) {
            f.sender = g(s.clone(), 0.62, format!("The email it came with is from {s}."));
        }
        if let Some(d) = date.filter(|_| f.date.as_ref().is_none_or(|x| x.sure < 0.5)) {
            f.date = g(d, 0.55, "The day the email was sent.".into());
        }
        if let Some(s) = subject.filter(|_| f.title.is_none()) {
            f.title = g(s.chars().take(70).collect(), 0.5, "The subject of the email it came with.".into());
        }
        Ok(())
    }

    fn apply_rules(&self, c: &Connection, body: &[String], f: &mut Facts) -> Res<()> {
        let all = rules(c)?;
        let at = |p: &str| -> Option<u32> { let p = plain(p); body.iter().position(|b| !p.is_empty() && b.contains(&p)).map(|i| i as u32) };
        let make = |r: &Rule, page: Option<u32>| Guess { value: r.value.clone(), sure: r.sure, why: format!("Your rule: {}", r.sentence), quote: None, page, at: None, rule: Some(r.id) };
        // Who it is from comes first, because other rules build on it. Such a rule exists because a person
        // corrected or wrote it, so it beats our own reading, however sure that was.
        for r in all.iter().filter(|r| r.enabled && r.field == "text" && r.target == "sender") {
            if let Some(p) = at(&r.phrase)
                && f.sender.as_ref().is_none_or(|g| g.rule.is_none() || r.sure > g.sure)
            {
                f.sender = Some(make(r, Some(p)));
            }
        }
        let sender = f.sender.as_ref().map(|s| (plain(&s.value), s.sure));
        for r in all.iter().filter(|r| r.enabled && r.target != "sender") {
            let (page, limit) = if r.field == "sender" {
                match &sender {
                    // A rule about a sender is only as sure as the sender itself.
                    Some((s, sure)) if *s == plain(&r.phrase) => (None, *sure + 0.03),
                    _ => continue,
                }
            } else {
                match at(&r.phrase) {
                    Some(p) => (Some(p), 1.0),
                    None => continue,
                }
            };
            let mut g = make(r, page);
            g.sure = g.sure.min(limit);
            match r.target.as_str() {
                "kind" if f.kind.as_ref().is_none_or(|k| g.sure > k.sure || (k.value == g.value && k.rule.is_none())) => f.kind = Some(g),
                "drawer" => {
                    if let Ok(d) = r.value.parse::<i64>()
                        && f.drawer.as_ref().is_none_or(|k| g.sure > k.sure)
                        && c.prepare_cached("SELECT 1 FROM drawers WHERE id = ?1 AND recipient IS NULL")?.exists([d])?
                    {
                        f.drawer = Some(Guess { value: d, sure: g.sure, why: g.why, quote: None, page, at: None, rule: g.rule });
                    }
                }
                "tag" => match f.tags.iter_mut().find(|t| t.value.eq_ignore_ascii_case(&r.value)) {
                    Some(t) if g.sure > t.sure => *t = g,
                    Some(_) => {}
                    None => f.tags.push(g),
                },
                _ => {}
            }
        }
        Ok(())
    }

    /// Compare what was suggested with what a person filed, and adjust the rules.
    pub(super) fn learn(&self, id: i64, slip: &Slip) -> Res<Vec<Learned>> {
        if self.setting("learn")?.is_some_and(|v| v == "0") {
            return Ok(vec![]);
        }
        let pages = self.words(id)?;
        let c = self.c();
        let facts: String = c.query_row("SELECT facts FROM docs WHERE id = ?1", [id], |r| r.get(0))?;
        let f: Facts = serde_json::from_str(&facts).unwrap_or_default();
        let first_time = f.checked.is_empty();
        let mut new: Vec<i64> = Vec::new();
        let score = |rule: Option<i64>, right: bool| -> Res<()> {
            if let Some(r) = rule.filter(|_| first_time) {
                c.execute(&format!("UPDATE rules SET {k} = {k} + 1 WHERE id = ?1", k = if right { "hits" } else { "misses" }), [r])?;
            }
            Ok(())
        };
        let add = |field: &str, op: &str, phrase: &str, target: &str, value: &str| -> Res<Option<i64>> {
            if c.prepare_cached("SELECT 1 FROM rules WHERE field = ?1 AND lower(phrase) = lower(?2) AND target = ?3 AND value = ?4")?.exists([field, phrase, target, value])? {
                return Ok(None);
            }
            // One phrase cannot mean two senders, types or drawers: the newest word counts.
            if target != "tag" {
                let old: Option<(i64, i64, i64)> = c.query_row("SELECT id, hits, misses FROM rules WHERE field = ?1 AND lower(phrase) = lower(?2) AND target = ?3", [field, phrase, target], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).optional()?;
                if let Some((old, hits, misses)) = old {
                    if hits > misses + 1 {
                        return Ok(None);
                    }
                    c.execute("UPDATE rules SET value = ?2, hits = 1, misses = 0, enabled = 1 WHERE id = ?1", params![old, value])?;
                    return Ok(Some(old));
                }
            }
            c.execute("INSERT INTO rules (field, op, phrase, target, value, origin, hits, created) VALUES (?1, ?2, ?3, ?4, ?5, 'learned', 1, ?6)", params![field, op, phrase, target, value, now()])?;
            Ok(Some(c.last_insert_rowid()))
        };
        let Some(sender) = slip.sender.as_deref().map(str::trim).filter(|s| !s.is_empty()) else { return Ok(vec![]) };
        let same = |a: &str, b: &str| plain(a.trim()) == plain(b.trim());
        match &f.sender {
            Some(g) if same(&g.value, sender) => score(g.rule, true)?,
            g => {
                if let Some(g) = g {
                    score(g.rule, false)?;
                }
                let body = pages.iter().map(|p| plain(&text::join(p))).collect::<Vec<_>>().join("\n");
                // The web address on the letter is the steadiest mark; otherwise the line we mistook for the sender.
                let mark = extract::web_mark(&pages).or_else(|| (!body.contains(&plain(sender))).then(|| g.as_ref().filter(|g| g.at.is_some() && g.value.chars().count() > 5).map(|g| g.value.clone())).flatten());
                if let Some(m) = mark {
                    new.extend(add("text", "contains", &m, "sender", sender)?);
                }
            }
        }
        if let Some(kind) = slip.kind.as_deref().map(str::trim).filter(|k| !k.is_empty()) {
            match &f.kind {
                Some(g) if same(&g.value, kind) => score(g.rule, true)?,
                g => {
                    if let Some(g) = g {
                        score(g.rule, false)?;
                    }
                    new.extend(add("sender", "is", sender, "kind", kind)?);
                }
            }
        }
        if let Some(d) = slip.drawer {
            match &f.drawer {
                Some(g) if g.value == d && g.rule.is_some() => score(g.rule, true)?,
                g => {
                    if let Some(g) = g.as_ref().filter(|g| g.value != d) {
                        score(g.rule, false)?;
                    }
                    new.extend(add("sender", "is", sender, "drawer", &d.to_string())?);
                }
            }
        }
        for g in &f.tags {
            score(g.rule, slip.tags.iter().any(|t| same(t, &g.value)))?;
        }
        for t in slip.tags.iter().filter(|t| !f.tags.iter().any(|g| same(&g.value, t))) {
            new.extend(add("sender", "is", sender, "tag", t.trim())?);
        }
        let all = rules(&c)?;
        Ok(new.into_iter().filter_map(|id| all.iter().find(|r| r.id == id).map(|r| Learned { id, text: r.sentence.clone() })).collect())
    }

    /// Look again at everything still waiting, with the rules as they are now.
    pub fn guess_inbox(&self) -> Res<Vec<i64>> {
        let ids: Vec<i64> = self.c().prepare_cached("SELECT id FROM docs WHERE state = 'inbox' AND reading = 'done'")?.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
        for id in &ids {
            self.guess(*id)?;
        }
        Ok(ids)
    }

    pub fn rules(&self) -> Res<Vec<Rule>> {
        rules(&self.c())
    }

    pub fn rule_save(&self, id: Option<i64>, field: &str, phrase: &str, target: &str, value: &str) -> Res<i64> {
        let (phrase, value) = (phrase.trim(), value.trim());
        if !matches!(field, "text" | "sender") || !matches!(target, "sender" | "kind" | "drawer" | "tag" | "auto") || (target == "auto" && field != "sender") || (field == "sender" && target == "sender") {
            return Err(AppError::internal("rule shape"));
        }
        if plain(phrase).chars().count() < 3 {
            return Err(AppError::new("rule", "Use at least three letters to look for.", "A web address or a customer number works well."));
        }
        if value.is_empty() {
            return Err(AppError::new("rule", "Say what the rule should fill in.", "Choose or type a value."));
        }
        let c = self.c();
        let op = if field == "sender" { "is" } else { "contains" };
        match id {
            Some(i) => {
                c.execute("UPDATE rules SET field = ?2, op = ?3, phrase = ?4, target = ?5, value = ?6, origin = 'yours', hits = max(hits, 1), misses = 0 WHERE id = ?1", params![i, field, op, phrase, target, value])?;
                Ok(i)
            }
            None => {
                if let Some(old) = c.query_row("SELECT id FROM rules WHERE field = ?1 AND lower(phrase) = lower(?2) AND target = ?3 AND (value = ?4 OR ?3 != 'tag')", [field, phrase, target, value], |r| r.get::<_, i64>(0)).optional()? {
                    c.execute("UPDATE rules SET value = ?2, origin = 'yours', hits = max(hits, 3), misses = 0, enabled = 1 WHERE id = ?1", params![old, value])?;
                    return Ok(old);
                }
                c.execute("INSERT INTO rules (field, op, phrase, target, value, origin, hits, created) VALUES (?1, ?2, ?3, ?4, ?5, 'yours', 3, ?6)", params![field, op, phrase, target, value, now()])?;
                Ok(c.last_insert_rowid())
            }
        }
    }

    pub fn rule_switch(&self, id: i64, on: bool) -> Res<()> {
        self.c().execute("UPDATE rules SET enabled = ?2 WHERE id = ?1", params![id, on])?;
        Ok(())
    }

    pub fn rule_delete(&self, id: i64) -> Res<()> {
        self.c().execute("DELETE FROM rules WHERE id = ?1", [id])?;
        Ok(())
    }
}
