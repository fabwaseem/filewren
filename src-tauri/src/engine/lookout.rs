// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum
//! The lookout: what the archive as a whole tells that no single paper does. A statement that never came,
//! a price that went up, a contract about to renew, a payment without a paper.
use super::archive::{Archive, now, today};
use crate::core::extract;
use crate::core::parse::{self, Money};
use crate::core::pay::{self, Bill, Match};
use crate::core::series::{self, Paper, Rhythm};
use crate::core::statement::{self, Statement};
use crate::core::terms::{self, Terms};
use crate::core::text::plain;
use crate::db;
use crate::error::{AppError, Res};
use rusqlite::params;
use serde::Serialize;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

/// The invented papers are looked at as on the day they were made up for, whenever somebody tries them.
pub const SAMPLE_DAY: &str = "2026-12-24";

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Finding {
    pub key: String,
    /// `missing`, `late`, `rise`, `notice`, `twice`, `differs`, `nopaper` or `unpaid`
    pub what: &'static str,
    pub sender: String,
    pub kind: Option<String>,
    pub title: Option<String>,
    pub reference: Option<String>,
    /// The day it is about. For `notice`, the last day to act.
    pub date: String,
    /// For `notice`: when the contract ends or goes on.
    pub ends: Option<String>,
    pub docs: Vec<i64>,
    pub was: Option<Money>,
    pub now: Option<Money>,
    /// Money at stake in a year.
    pub stake: Option<Money>,
    pub every: Option<i32>,
    pub count: usize,
    pub same_season: bool,
    pub renews: bool,
    /// The words it rests on.
    pub quote: Option<String>,
    pub sure: f32,
    /// Rests on values nobody has checked yet.
    pub unchecked: bool,
    /// `open`, `done` or `later`
    pub state: String,
    pub until: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Series {
    pub key: String,
    pub sender: String,
    pub kind: String,
    pub title: Option<String>,
    pub reference: Option<String>,
    /// The person does not want to hear about it.
    pub off: bool,
    #[serde(flatten)]
    pub rhythm: Rhythm,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Account {
    pub doc: i64,
    pub sender: String,
    pub reference: Option<String>,
    pub date: String,
    pub from: String,
    pub to: String,
    pub currency: String,
    pub off: Option<i64>,
    pub payments: usize,
    pub covered: usize,
    pub bare: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BankLine {
    pub key: String,
    #[serde(flatten)]
    pub line: statement::Line,
    #[serde(rename = "match")]
    pub found: Match,
    /// `paper` or `needless`, when a person decided it.
    pub said: Option<&'static str>,
    pub paper: Option<Brief>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Brief {
    pub id: i64,
    pub sender: Option<String>,
    pub kind: Option<String>,
    pub title: Option<String>,
    pub date: Option<String>,
    pub amount: Option<i64>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Look {
    pub day: String,
    pub findings: Vec<Finding>,
    pub series: Vec<Series>,
    pub accounts: Vec<Account>,
    /// Locked drawers it could not look in.
    pub closed: Vec<String>,
    pub looked_at: usize,
    #[serde(skip)]
    pub lines: HashMap<i64, (Statement, Vec<BankLine>)>,
}

/// What the lookout remembers between two looks.
#[derive(Default)]
pub struct Memory {
    last: Option<(i64, String, Arc<Look>)>,
    statements: HashMap<(i64, i64, String), Statement>,
}

struct Doc {
    id: i64,
    rev: i64,
    waiting: bool,
    date: String,
    sender: String,
    kind: String,
    title: Option<String>,
    amount: Option<i64>,
    currency: String,
    terms: Terms,
    checked: bool,
}

/// Names never go into the tables that only remember what was dealt with: they may come from a locked drawer.
fn seal(parts: &[&str]) -> String {
    crate::core::intake::hash_bytes(parts.join("\u{1f}").as_bytes())[..20].to_string()
}

/// The letters of a payee, without the numbers that change every month.
fn payee(text: &str) -> String {
    plain(text).split(|c: char| !c.is_alphanumeric()).filter(|t| t.len() > 1 && !t.chars().any(|c| c.is_ascii_digit())).take(4).collect::<Vec<_>>().join(" ")
}

/// Papers of these kinds come when they come.
const NO_RHYTHM: &[&str] = &["Receipt", "Letter", "Medical letter", "Ticket or booking", "Notice", "Warranty", "Certificate", "Contract"];
const PAYABLE: &[&str] = &["Bill", "Invoice", "Receipt", "Insurance policy", "Tax notice", "Contract", "Payslip", "Ticket or booking", "Warranty", "Notice"];

impl Archive {
    pub fn day(&self) -> String {
        if self.sample { SAMPLE_DAY.into() } else { today() }
    }

    /// Papers read by an older version have no small print on record yet.
    fn catch_up(&self) -> Res<()> {
        let old: Vec<i64> = self.c().prepare_cached("SELECT id FROM v_docs WHERE state != 'discarded' AND reading = 'done' AND coalesce(json_extract(facts, '$.terms.v'), 0) != ?1")?.query_map([terms::VERSION], |r| r.get(0))?.collect::<Result<_, _>>()?;
        let month_first = self.setting("monthFirst")?.is_some_and(|v| v == "1");
        // Read without holding the catalogue, write in batches: searching goes on meanwhile.
        for part in old.chunks(200) {
            let found: Vec<(i64, String)> = part.iter().map(|id| Ok((*id, serde_json::to_string(&extract::terms(&self.words(*id)?, month_first))?))).collect::<Res<_>>()?;
            let c = self.c();
            let t = c.unchecked_transaction()?;
            for (id, terms) in found {
                let Ok(s) = db::home(&t, id) else { continue };
                t.prepare_cached(&format!("UPDATE {s}.docs SET facts = json_set(facts, '$.terms', json(?2)) WHERE id = ?1"))?.execute(params![id, terms])?;
            }
            t.commit()?;
        }
        Ok(())
    }

    fn papers(&self) -> Res<Vec<Doc>> {
        let c = self.c();
        let mut s = c.prepare_cached("SELECT id, rev, state, date, sender, coalesce(kind, ''), title, amount, coalesce(currency, ''), json_extract(facts, '$.terms'), instr(coalesce(json_extract(facts, '$.checked'), ''), '\"date\"') > 0 FROM v_docs WHERE state != 'discarded' AND reading = 'done' AND date IS NOT NULL AND sender IS NOT NULL ORDER BY date, id")?;
        let v = s
            .query_map([], |r| {
                Ok(Doc {
                    id: r.get(0)?,
                    rev: r.get(1)?,
                    waiting: r.get::<_, String>(2)? == "inbox",
                    date: r.get(3)?,
                    sender: r.get(4)?,
                    kind: r.get(5)?,
                    title: r.get(6)?,
                    amount: r.get(7)?,
                    currency: r.get(8)?,
                    terms: r.get::<_, Option<String>>(9)?.and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default(),
                    checked: r.get(10)?,
                })
            })?
            .collect::<Result<_, _>>()?;
        Ok(v)
    }

    pub fn look(&self) -> Res<Arc<Look>> {
        let day = self.day();
        let mut mem = self.lookout.lock().unwrap_or_else(|e| e.into_inner());
        let changes = |a: &Archive| -> Res<i64> { Ok(a.c().query_row("SELECT total_changes()", [], |r| r.get(0))?) };
        let before = changes(self)?;
        if let Some((n, d, l)) = &mem.last
            && *n == before
            && *d == day
        {
            return Ok(l.clone());
        }
        self.catch_up()?;
        let docs = self.papers()?;
        let mut look = Look { day: day.clone(), looked_at: docs.len(), closed: self.drawers()?.into_iter().filter(|d| !d.open && d.count > 0).map(|d| d.name).collect(), ..Default::default() };
        self.regulars(&docs, &day, &mut look)?;
        self.contracts(&docs, &day, &mut look)?;
        self.doubles(&docs, &mut look);
        self.bank(&docs, &day, &mut look, &mut mem)?;
        self.settle_findings(&mut look)?;
        let l = Arc::new(look);
        mem.last = Some((changes(self)?, day, l.clone()));
        Ok(l)
    }

    fn regulars(&self, docs: &[Doc], day: &str, look: &mut Look) -> Res<()> {
        let mut groups: BTreeMap<(String, &str), Vec<&Doc>> = BTreeMap::new();
        for d in docs.iter().filter(|d| !d.kind.is_empty() && !NO_RHYTHM.contains(&d.kind.as_str())) {
            // Some months a bill is called an invoice.
            let kind = if d.kind == "Invoice" { "Bill" } else { d.kind.as_str() };
            groups.entry((plain(&d.sender), kind)).or_default().push(d);
        }
        let off: HashSet<String> = self.c().prepare_cached("SELECT key FROM minded WHERE what = 'off'")?.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
        for ((sender, kind), ds) in groups {
            for (part, ds) in apart(kind, ds) {
                let ps: Vec<Paper> = ds.iter().map(|d| Paper { id: d.id, date: d.date.clone(), amount: d.amount, currency: d.currency.clone() }).collect();
                let Some(r) = series::rhythm(&ps, day) else { continue };
                let last = ds[ds.len() - 1];
                let key = seal(&["series", &sender, kind, &part]);
                let s = Series { off: off.contains(&key), key, sender: last.sender.clone(), kind: last.kind.clone(), title: last.title.clone().filter(|_| kind == "Insurance policy"), reference: last.terms.reference.as_ref().map(|g| g.value.clone()), rhythm: r };
                if !s.off && s.rhythm.sure >= 0.5 {
                    self.series_findings(&s, &ds, day, look);
                }
                look.series.push(s);
            }
        }
        look.series.sort_by(|a, b| (a.rhythm.ended, a.off, plain(&a.sender), &a.kind).cmp(&(b.rhythm.ended, b.off, plain(&b.sender), &b.kind)));
        Ok(())
    }

    fn series_findings(&self, s: &Series, ds: &[&Doc], day: &str, look: &mut Look) {
        let base = Finding { sender: s.sender.clone(), kind: Some(s.kind.clone()), title: s.title.clone(), reference: s.reference.clone(), every: Some(s.rhythm.every), sure: s.rhythm.sure, count: s.rhythm.slots.iter().filter(|x| !x.docs.is_empty()).count(), ..Default::default() };
        let recent = parse::parse_iso(day).map(|d| parse::format_iso(parse::add_months(d, -24))).unwrap_or_default();
        let slots = &s.rhythm.slots;
        for (i, x) in slots.iter().enumerate().filter(|(_, x)| x.docs.is_empty() && x.date > recent) {
            // The papers on either side show that something belongs between them.
            let left = slots[..i].iter().rev().find_map(|y| y.docs.last());
            let right = slots[i..].iter().find_map(|y| y.docs.first());
            look.findings.push(Finding { key: seal(&["missing", &s.key, &x.date[..7]]), what: "missing", date: x.date.clone(), docs: left.into_iter().chain(right).copied().collect(), ..base.clone() });
        }
        if s.rhythm.late {
            look.findings.push(Finding { key: seal(&["late", &s.key, &s.rhythm.next[..7]]), what: "late", date: s.rhythm.next.clone(), docs: slots.iter().rev().find_map(|x| x.docs.last()).copied().into_iter().collect(), ..base.clone() });
        }
        if let Some(r) = &s.rhythm.rise
            && let Some(d) = ds.iter().find(|d| d.id == r.doc)
            && !d.waiting
            && !s.rhythm.ended
        {
            let m = |minor| Some(Money { minor, currency: s.rhythm.currency.clone() });
            look.findings.push(Finding { key: seal(&["rise", &r.doc.to_string(), &r.now.to_string()]), what: "rise", date: d.date.clone(), docs: vec![r.before, r.doc], was: m(r.was), now: m(r.now), stake: m(r.yearly), same_season: r.same_season, unchecked: ds.iter().any(|d| (d.id == r.doc || d.id == r.before) && !d.checked), ..base });
        }
    }

    fn contracts(&self, docs: &[Doc], day: &str, look: &mut Look) -> Res<()> {
        let Some(t) = parse::parse_iso(day) else { return Ok(()) };
        let soon = parse::format_iso(parse::add_days(t, 75));
        for d in docs.iter().filter(|d| !d.waiting) {
            let Some(n) = &d.terms.notice else { continue };
            // A date the person has put on the slip counts for more than one we worked out.
            let set: Option<String> = self.c().prepare_cached("SELECT min(date) FROM v_reminders WHERE doc = ?1 AND done IS NULL AND kind IN ('renewal', 'expiry') AND date >= ?2")?.query_row(params![d.id, day], |r| r.get(0))?;
            let renews = d.terms.renews.is_some();
            let mut end = match set.or_else(|| d.terms.ends.as_ref().map(|g| g.value.clone())) {
                Some(e) => e,
                None => continue,
            };
            // One that goes on by itself comes round again every year.
            while renews && end.as_str() < day {
                let Some(e) = parse::parse_iso(&end) else { break };
                end = parse::format_iso(parse::add_months(e, 12));
            }
            let Some(by) = n.value.before(&end) else { continue };
            if by.as_str() < day || by > soon {
                continue;
            }
            let yearly = d.amount.filter(|a| *a > 0).map(|a| Money { minor: a * if d.kind == "Contract" { 12 } else { 1 }, currency: d.currency.clone() });
            look.findings.push(Finding { key: seal(&["notice", &d.id.to_string(), &end]), what: "notice", sender: d.sender.clone(), kind: Some(d.kind.clone()), title: d.title.clone(), reference: d.terms.reference.as_ref().map(|g| g.value.clone()), date: by, ends: Some(end), docs: vec![d.id], stake: yearly, renews, quote: n.quote.clone(), sure: n.sure, count: 1, ..Default::default() });
        }
        Ok(())
    }

    /// The same bill twice, as two different papers.
    fn doubles(&self, docs: &[Doc], look: &mut Look) {
        let mut same: HashMap<(String, i64, &str), Vec<&Doc>> = HashMap::new();
        for d in docs.iter().filter(|d| matches!(d.kind.as_str(), "Bill" | "Invoice")) {
            if let Some(a) = d.amount.filter(|a| *a > 0) {
                same.entry((plain(&d.sender), a, d.currency.as_str())).or_default().push(d);
            }
        }
        for v in same.into_values() {
            for w in v.windows(2) {
                let (a, b) = (w[0], w[1]);
                let near = match (parse::parse_iso(&a.date), parse::parse_iso(&b.date)) {
                    (Some(x), Some(y)) => (y - x).whole_days().abs(),
                    _ => continue,
                };
                let number = |d: &Doc| d.terms.invoice.as_ref().map(|g| terms::bare(&g.value));
                let twice = match (number(a), number(b)) {
                    (Some(x), Some(y)) => x == y && near < 200,
                    _ => near <= 8,
                };
                if twice {
                    look.findings.push(Finding { key: seal(&["twice", &a.id.to_string(), &b.id.to_string()]), what: "twice", sender: b.sender.clone(), kind: Some(b.kind.clone()), date: b.date.clone(), docs: vec![a.id, b.id], now: b.amount.map(|minor| Money { minor, currency: b.currency.clone() }), stake: b.amount.map(|minor| Money { minor, currency: b.currency.clone() }), reference: b.terms.invoice.as_ref().map(|g| g.value.clone()), sure: 0.75, count: 2, ..Default::default() });
                }
            }
        }
    }

    fn bank(&self, docs: &[Doc], day: &str, look: &mut Look, mem: &mut Memory) -> Res<()> {
        let set = self.settings()?;
        let (month_first, own) = (set.get("monthFirst").is_some_and(|v| v == "1"), set.get("currency").cloned().unwrap_or_else(|| "GBP".into()));
        let mut all: Vec<(&Doc, Statement)> = Vec::new();
        for d in docs.iter().filter(|d| d.kind == "Bank statement") {
            let k = (d.id, d.rev, d.date.clone());
            let s = match mem.statements.get(&k) {
                Some(s) => s.clone(),
                None => {
                    let s = statement::read(&self.words(d.id)?, &d.date, &own, month_first);
                    mem.statements.insert(k, s.clone());
                    s
                }
            };
            if !s.lines.is_empty() {
                all.push((d, s));
            }
        }
        // Nothing of a drawer that was locked again may stay in memory.
        let now: HashMap<i64, (i64, &str)> = docs.iter().map(|d| (d.id, (d.rev, d.date.as_str()))).collect();
        mem.statements.retain(|k, _| now.get(&k.0) == Some(&(k.1, k.2.as_str())));
        if all.is_empty() {
            return Ok(());
        }
        let said: HashMap<String, (String, Option<i64>)> = self.c().prepare_cached("SELECT key, what, doc FROM bank_marks")?.query_map([], |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?))))?.collect::<Result<_, _>>()?;
        let mut keys: Vec<Vec<String>> = Vec::new();
        for (d, s) in &all {
            let mut n: HashMap<String, usize> = HashMap::new();
            keys.push(s.lines.iter().map(|l| {
                let id = format!("{}\u{1f}{}\u{1f}{}\u{1f}{}", d.id, l.date, l.minor, l.out);
                let i = n.entry(id.clone()).or_default();
                *i += 1;
                seal(&["line", &id, &i.to_string()])
            }).collect());
        }
        let taken: HashSet<i64> = said.values().filter_map(|s| s.1).collect();
        let bills: Vec<Bill> = docs
            .iter()
            .filter(|d| PAYABLE.contains(&d.kind.as_str()) && !taken.contains(&d.id))
            .filter_map(|d| {
                let marks = [&d.terms.reference, &d.terms.invoice].into_iter().flatten().map(|g| terms::bare(&g.value)).collect();
                Some(Bill { id: d.id, date: d.date.clone(), sender: d.sender.clone(), marks, minor: d.amount.filter(|a| *a > 0)?, currency: d.currency.clone(), lasting: d.kind == "Contract", income: d.kind == "Payslip" })
            })
            .collect();
        // All statements together, so that no paper explains two payments.
        let mut found: Vec<Vec<Match>> = all.iter().map(|(_, s)| vec![Match::None; s.lines.len()]).collect();
        let currencies: HashSet<&str> = all.iter().map(|(_, s)| s.currency.as_str()).collect();
        for cur in currencies {
            let spots: Vec<(usize, usize)> = all.iter().enumerate().filter(|(_, (_, s))| s.currency == cur).flat_map(|(i, (_, s))| (0..s.lines.len()).map(move |j| (i, j))).filter(|(i, j)| !said.contains_key(&keys[*i][*j])).collect();
            let lines: Vec<statement::Line> = spots.iter().map(|(i, j)| all[*i].1.lines[*j].clone()).collect();
            for (m, (i, j)) in pay::pair(&lines, cur, &bills).into_iter().zip(&spots) {
                found[*i][*j] = m;
            }
        }
        let by_id: HashMap<i64, &Doc> = docs.iter().map(|d| (d.id, d)).collect();
        let brief = |id: i64| by_id.get(&id).map(|d| Brief { id, sender: Some(d.sender.clone()), kind: Some(d.kind.clone()).filter(|k| !k.is_empty()), title: d.title.clone(), date: Some(d.date.clone()), amount: d.amount });
        let mut paid: HashSet<i64> = taken.clone();
        let mut spans: Vec<(String, String)> = Vec::new();
        for (i, (d, s)) in all.iter().enumerate() {
            let money = |minor| Some(Money { minor, currency: s.currency.clone() });
            let mut lines: Vec<BankLine> = Vec::new();
            for (j, l) in s.lines.iter().enumerate() {
                let key = keys[i][j].clone();
                let (found, said) = match said.get(&key) {
                    Some((w, Some(doc))) if w == "paper" => (if by_id.contains_key(doc) { Match::Paper { doc: *doc } } else { Match::None }, Some("paper")),
                    Some((w, _)) if w == "needless" => (Match::None, Some("needless")),
                    _ if said.contains_key(&seal(&["payee", &payee(&l.text)])) && matches!(found[i][j], Match::None) => (Match::None, Some("needless")),
                    _ => (found[i][j], None),
                };
                let paper = match found {
                    Match::Paper { doc } | Match::Perhaps { doc } | Match::Differs { doc, .. } => {
                        paid.insert(doc);
                        brief(doc)
                    }
                    Match::None => None,
                };
                if let (Match::Differs { doc, by }, None) = (found, said) {
                    let p = by_id.get(&doc);
                    look.findings.push(Finding { key: seal(&["differs", &key]), what: "differs", sender: p.map(|p| p.sender.clone()).unwrap_or_default(), kind: p.map(|p| p.kind.clone()), reference: p.and_then(|p| p.terms.reference.as_ref().or(p.terms.invoice.as_ref()).map(|g| g.value.clone())), date: l.date.clone(), docs: vec![d.id, doc], was: money(l.minor - by), now: money(l.minor), stake: money(by.abs()), quote: Some(l.text.clone()), sure: 0.7, count: 1, unchecked: p.is_some_and(|p| !p.checked), ..Default::default() });
                }
                lines.push(BankLine { key, line: l.clone(), found, said, paper });
            }
            // The same payee and amount again within three weeks.
            for (j, l) in s.lines.iter().enumerate().filter(|(_, l)| l.out && l.minor >= 1000) {
                let like: Vec<usize> = s.lines.iter().enumerate().filter(|(_, x)| x.out && x.minor == l.minor && payee(&x.text) == payee(&l.text)).map(|x| x.0).collect();
                let near = |a: &str, b: &str| parse::parse_iso(a).zip(parse::parse_iso(b)).is_some_and(|(a, b)| (b - a).whole_days().abs() <= 21);
                if like.len() == 2 && like[1] == j && near(&s.lines[like[0]].date, &l.date) && lines[like[0]].said.is_none() && lines[j].said.is_none() && !(matches!(lines[like[0]].found, Match::Paper { .. }) && matches!(lines[j].found, Match::Paper { .. })) {
                    look.findings.push(Finding { key: seal(&["again", &lines[j].key]), what: "twice", sender: l.text.clone(), date: l.date.clone(), docs: vec![d.id], now: money(l.minor), stake: money(l.minor), quote: Some(l.text.clone()), sure: 0.6, count: 2, ..Default::default() });
                }
            }
            let out: Vec<&BankLine> = lines.iter().filter(|l| l.line.out).collect();
            let bare = out.iter().filter(|l| l.paper.is_none() && l.said.is_none()).count();
            let from = s.lines.iter().map(|l| l.date.clone()).min().unwrap_or_default();
            let to = s.lines.iter().map(|l| l.date.clone()).max().unwrap_or_default().max(d.date.clone());
            let reference = d.terms.reference.as_ref().map(|g| g.value.clone());
            if bare > 0 {
                let sum: i64 = out.iter().filter(|l| l.paper.is_none() && l.said.is_none()).map(|l| l.line.minor).sum();
                look.findings.push(Finding { key: seal(&["nopaper", &d.id.to_string(), &bare.to_string()]), what: "nopaper", sender: d.sender.clone(), kind: Some(d.kind.clone()), reference: reference.clone(), date: d.date.clone(), docs: vec![d.id], count: bare, now: money(sum), sure: if s.off == Some(0) { 0.95 } else { 0.7 }, ..Default::default() });
            }
            // A statement begins the day after the one before; its first payment may be days later.
            let begin = parse::parse_iso(&to).map(|t| parse::format_iso(parse::add_days(parse::add_months(t, -1), 1))).unwrap_or_default().min(from.clone());
            spans.push((begin, to.clone()));
            look.accounts.push(Account { doc: d.id, sender: d.sender.clone(), reference, date: d.date.clone(), from, to, currency: s.currency.clone(), off: s.off, payments: out.len(), covered: out.len() - bare, bare });
            look.lines.insert(d.id, (s.clone(), lines));
        }
        look.accounts.sort_by(|a, b| b.date.cmp(&a.date).then(b.doc.cmp(&a.doc)));
        self.unpaid(docs, day, &spans, &paid, look)
    }

    /// Bills whose payment should be on a statement we hold, and is not.
    fn unpaid(&self, docs: &[Doc], day: &str, spans: &[(String, String)], paid: &HashSet<i64>, look: &mut Look) -> Res<()> {
        // Only senders that are usually paid from these accounts.
        let usual: HashSet<String> = docs.iter().filter(|d| paid.contains(&d.id)).map(|d| plain(&d.sender)).collect();
        for d in docs.iter().filter(|d| !d.waiting && !paid.contains(&d.id) && matches!(d.kind.as_str(), "Bill" | "Invoice") && d.amount.is_some_and(|a| a > 0) && usual.contains(&plain(&d.sender))) {
            let Some(from) = parse::parse_iso(&d.date) else { continue };
            let until = parse::format_iso(parse::add_days(from, 62));
            // Every day from the bill to two months later has to be on some statement.
            let mut at = d.date.clone();
            let mut v: Vec<&(String, String)> = spans.iter().collect();
            v.sort();
            for (a, b) in v {
                if *a <= at && *b >= at {
                    at = parse::parse_iso(b).map(|b| parse::format_iso(parse::add_days(b, 1))).unwrap_or(at);
                }
            }
            if at > until && until.as_str() < day {
                look.findings.push(Finding { key: seal(&["unpaid", &d.id.to_string()]), what: "unpaid", sender: d.sender.clone(), kind: Some(d.kind.clone()), reference: d.terms.invoice.as_ref().or(d.terms.reference.as_ref()).map(|g| g.value.clone()), date: d.date.clone(), docs: vec![d.id], now: d.amount.map(|minor| Money { minor, currency: d.currency.clone() }), stake: d.amount.map(|minor| Money { minor, currency: d.currency.clone() }), sure: 0.6, count: 1, unchecked: !d.checked, ..Default::default() });
            }
        }
        Ok(())
    }

    /// Leave out what was dealt with, and put the most pressing first.
    fn settle_findings(&self, look: &mut Look) -> Res<()> {
        let minded: HashMap<String, (String, Option<String>)> = self.c().prepare_cached("SELECT key, what, until FROM minded WHERE what != 'off'")?.query_map([], |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?))))?.collect::<Result<_, _>>()?;
        for f in &mut look.findings {
            f.state = match minded.get(&f.key) {
                Some((w, Some(u))) if w == "later" && u.as_str() > look.day.as_str() => {
                    f.until = Some(u.clone());
                    "later".into()
                }
                Some((w, _)) if w == "done" => "done".into(),
                _ => "open".into(),
            };
        }
        let rank = |f: &Finding| match f.what {
            "notice" => 0,
            "differs" | "twice" => 1,
            "missing" => 2,
            "rise" => 3,
            "late" => 4,
            "unpaid" => 5,
            _ => 6,
        };
        look.findings.sort_by(|a, b| rank(a).cmp(&rank(b)).then_with(|| if a.what == "notice" { a.date.cmp(&b.date) } else { b.date.cmp(&a.date) }).then(a.key.cmp(&b.key)));
        look.findings.dedup_by(|a, b| a.key == b.key);
        Ok(())
    }

    /// `done`, `later` with a day, `off` for a whole series, or empty to bring it back.
    pub fn mind(&self, key: &str, what: &str, until: Option<&str>) -> Res<()> {
        if key.len() != 20 || !key.bytes().all(|b| b.is_ascii_hexdigit()) || !matches!(what, "" | "done" | "later" | "off") {
            return Err(AppError::internal("finding"));
        }
        if until.is_some_and(|u| parse::parse_iso(u).is_none()) || (what == "later" && until.is_none()) {
            return Err(AppError::new("date", "That is not a date.", "Type it like 2026-03-14."));
        }
        let c = self.c();
        c.execute("DELETE FROM minded WHERE key = ?1", [key])?;
        if !what.is_empty() {
            c.execute("INSERT INTO minded (key, what, until, at) VALUES (?1, ?2, ?3, ?4)", params![key, what, until, now()])?;
        }
        Ok(())
    }

    /// Say which paper belongs to a payment, or that none is needed, for this one or for everything to that payee.
    pub fn bank_mark(&self, doc: i64, key: &str, what: &str, paper: Option<i64>, every: bool) -> Res<()> {
        let look = self.look()?;
        let line = look.lines.get(&doc).and_then(|l| l.1.iter().find(|l| l.key == key)).ok_or_else(AppError::missing)?;
        let k = if every { seal(&["payee", &payee(&line.line.text)]) } else { key.to_string() };
        let c = self.c();
        match (what, paper) {
            ("paper", Some(p)) => {
                db::home(&c, p)?;
                c.execute("INSERT OR REPLACE INTO bank_marks (key, what, doc) VALUES (?1, 'paper', ?2)", params![key, p])?;
            }
            ("needless", None) => {
                c.execute("INSERT OR REPLACE INTO bank_marks (key, what, doc) VALUES (?1, 'needless', NULL)", [k])?;
            }
            ("", None) => {
                c.execute("DELETE FROM bank_marks WHERE key IN (?1, ?2)", [key, &seal(&["payee", &payee(&line.line.text)])])?;
            }
            _ => return Err(AppError::internal("bank mark")),
        }
        Ok(())
    }

    /// Open findings nobody was told about yet. Telling them once is enough.
    pub fn news(&self) -> Res<usize> {
        let look = self.look()?;
        let c = self.c();
        let mut n = 0;
        for f in look.findings.iter().filter(|f| f.state == "open" && f.sure >= 0.6) {
            n += c.execute("INSERT OR IGNORE INTO told (key) VALUES (?1)", [&f.key])?;
        }
        Ok(n)
    }
}

/// One sender can send several rows of papers: two accounts, or a policy for the car and one for the house.
fn apart<'a>(kind: &str, ds: Vec<&'a Doc>) -> Vec<(String, Vec<&'a Doc>)> {
    let mut parts: BTreeMap<String, Vec<&Doc>> = BTreeMap::new();
    for d in &ds {
        let name = if kind == "Insurance policy" || kind == "Tax notice" {
            // Policy numbers change; what is insured does not.
            d.title.as_deref().map(|t| plain(t).split(|c: char| !c.is_alphabetic()).filter(|t| t.len() > 2).collect::<Vec<_>>().join(" "))
        } else {
            d.terms.reference.as_ref().map(|g| terms::bare(&g.value))
        };
        parts.entry(name.unwrap_or_default()).or_default().push(d);
    }
    // A number seen only once is more likely misread than a new account.
    let real = parts.iter().filter(|p| !p.0.is_empty() && p.1.len() > 1).count();
    if real <= 1 && kind != "Insurance policy" {
        let name = parts.iter().filter(|p| !p.0.is_empty()).max_by_key(|p| p.1.len()).map(|p| p.0.clone()).unwrap_or_default();
        return vec![(name, ds)];
    }
    parts.into_iter().collect()
}
