// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum
//! Which paper belongs to which payment. Each paper explains one payment, except contracts, which explain
//! the same one every month.
use super::parse::parse_iso;
use super::statement::Line;
use super::text::plain;
use serde::Serialize;
use std::collections::HashMap;

#[derive(Debug, Clone)]
pub struct Bill {
    pub id: i64,
    pub date: String,
    pub sender: String,
    /// Customer and invoice numbers, letters and digits only.
    pub marks: Vec<String>,
    pub minor: i64,
    pub currency: String,
    pub lasting: bool,
    /// Money that comes in: a payslip.
    pub income: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", tag = "is")]
pub enum Match {
    /// The amount and the name agree.
    Paper { doc: i64 },
    /// Only the amount agrees.
    Perhaps { doc: i64 },
    /// The name agrees, the amount does not.
    Differs { doc: i64, by: i64 },
    None,
}

const EMPTY: &[&str] = &["ltd", "limited", "plc", "gmbh", "inc", "the", "and", "und", "bank", "direct", "debit", "card", "payment", "group", "company", "services", "service"];

/// A name cut into the words that tell it apart.
struct Name {
    parts: Vec<String>,
    all: usize,
    glued: String,
}

impl Name {
    fn new(s: &str) -> Name {
        let p = plain(s);
        let parts: Vec<String> = p.split(|c: char| !c.is_alphanumeric()).filter(|t| t.len() > 2 && !EMPTY.contains(t)).map(String::from).collect();
        Name { all: parts.iter().map(String::len).sum(), glued: p.chars().filter(|c| c.is_alphanumeric()).collect(), parts }
    }
    /// How much of this sender's name the bank's line carries, 0 to 1. Banks shorten names: "TARNBRK WATER".
    fn on(&self, line: &Name) -> f32 {
        if self.all == 0 {
            return 0.0;
        }
        let hit: usize = self.parts.iter().filter(|x| line.parts.iter().any(|y| near(x, y))).map(String::len).sum();
        // Names written as one word: "HELIOTROPEENERGY".
        if hit < self.all && line.glued.contains(&self.parts.concat()) { 1.0 } else { hit as f32 / self.all as f32 }
    }
}

fn near(x: &str, y: &str) -> bool {
    let short = x.len().min(y.len());
    if short < 3 || x.as_bytes()[0] != y.as_bytes()[0] {
        return false;
    }
    x == y || (short >= 4 && (x.starts_with(y) || y.starts_with(x))) || (short >= 5 && shortened(x, y))
}

pub fn alike(sender: &str, line: &str) -> f32 {
    Name::new(sender).on(&Name::new(line))
}

/// The shorter word has the longer one's letters in order, with only a few left out.
fn shortened(x: &str, y: &str) -> bool {
    let (s, l) = if x.len() < y.len() { (x, y) } else { (y, x) };
    let mut it = l.chars();
    l.len() - s.len() <= 3 && s.chars().all(|c| it.any(|d| d == c))
}

pub fn pair(lines: &[Line], currency: &str, bills: &[Bill]) -> Vec<Match> {
    let mut out = vec![Match::None; lines.len()];
    let mut used = vec![false; bills.len()];
    let mut all: Vec<(f32, usize, usize, bool)> = Vec::new();
    // Only papers with the same amount or a similar name are worth comparing.
    let mut by_amount: HashMap<i64, Vec<usize>> = HashMap::new();
    let mut by_sender: HashMap<&str, Vec<usize>> = HashMap::new();
    for (j, b) in bills.iter().enumerate().filter(|(_, b)| b.currency == currency) {
        by_amount.entry(b.minor).or_default().push(j);
        by_sender.entry(&b.sender).or_default().push(j);
    }
    let names: HashMap<&str, Name> = by_sender.keys().map(|s| (*s, Name::new(s))).collect();
    let days: Vec<Option<time::Date>> = bills.iter().map(|b| parse_iso(&b.date)).collect();
    for (i, l) in lines.iter().enumerate() {
        let Some(day) = parse_iso(&l.date) else { continue };
        let text = Name::new(&l.text);
        let after = |j: usize| -> Option<i64> {
            let b = &bills[j];
            let n = (day - days[j]?).whole_days();
            (b.income != l.out && n >= -10 && n <= if b.lasting { 366 * 6 } else { 100 }).then_some(n)
        };
        let close = |n: i64| 0.1 * (1.0 - n.abs() as f32 / 100.0);
        for &j in by_amount.get(&l.minor).into_iter().flatten() {
            let b = &bills[j];
            let Some(n) = after(j) else { continue };
            let mark = b.marks.iter().any(|m| m.len() >= 5 && text.glued.contains(&m.to_lowercase()));
            let who = if mark { 1.0 } else { names.get(b.sender.as_str()).map_or(0.0, |s| s.on(&text)) };
            let close = if b.lasting { 0.0 } else { close(n) };
            if who >= 0.34 {
                all.push((1.0 + who + close, i, j, true));
            } else if n <= 45 && !b.lasting && l.minor >= 500 {
                all.push((0.5 + close, i, j, true));
            }
        }
        for (s, js) in &by_sender {
            let who = names[s].on(&text);
            if who < 0.6 {
                continue;
            }
            for &j in js {
                let b = &bills[j];
                if b.minor != l.minor && !b.lasting && (l.minor - b.minor).abs() * 2 < b.minor && let Some(n) = after(j).filter(|n| *n <= 60) {
                    all.push((0.2 + who * 0.1 + close(n), i, j, false));
                }
            }
        }
    }
    all.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
    for (score, i, j, same) in all {
        if out[i] != Match::None || (used[j] && !bills[j].lasting) {
            continue;
        }
        used[j] = true;
        let doc = bills[j].id;
        out[i] = if !same { Match::Differs { doc, by: lines[i].minor - bills[j].minor } } else if score >= 1.0 { Match::Paper { doc } } else { Match::Perhaps { doc } };
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn l(date: &str, text: &str, minor: i64) -> Line {
        Line { date: date.into(), text: text.into(), out: minor > 0, minor: minor.abs(), balance: None, page: 0, at: [0.0; 4] }
    }
    fn b(id: i64, date: &str, sender: &str, minor: i64) -> Bill {
        Bill { id, date: date.into(), sender: sender.into(), marks: vec![], minor, currency: "GBP".into(), lasting: false, income: false }
    }

    #[test]
    fn names_as_banks_write_them() {
        assert!(alike("Tarnbrook Water", "TARNBROOK WATER DD 4471") > 0.99);
        assert!(alike("Tarnbrook Water", "TARNBRK WATER") > 0.99);
        assert!(alike("Heliotrope Energy Ltd", "HELIOTROPEENERGY REF 22") > 0.99);
        assert!(alike("Ravelin Garage", "RAVELIN GAR") > 0.5);
        assert!(alike("Tarnbrook Water", "Fernbridge Grocers") < 0.01);
        assert!(alike("Marrow Water", "Tarnbrook Water") < 0.6);
    }

    #[test]
    fn each_paper_explains_one_payment() {
        let bills = [b(1, "2026-10-14", "Tarnbrook Water", 5872), b(2, "2026-10-20", "Quill Shop", 2900)];
        let v = pair(&[l("2026-11-03", "TARNBROOK WATER", 5872), l("2026-11-05", "TARNBROOK WATER", 5872), l("2026-11-08", "CARD 8812 NORTH ST", 2900), l("2026-11-09", "Cash", 4000)], "GBP", &bills);
        assert_eq!(v, [Match::Paper { doc: 1 }, Match::None, Match::Perhaps { doc: 2 }, Match::None]);
    }

    #[test]
    fn the_wrong_amount_is_named() {
        let v = pair(&[l("2026-11-10", "RAVELIN GARAGE", 26404)], "GBP", &[b(7, "2026-10-05", "Ravelin Garage", 25404)]);
        assert_eq!(v, [Match::Differs { doc: 7, by: 1000 }]);
        // An exact paper wins over a similar one.
        let v = pair(&[l("2026-11-10", "RAVELIN GARAGE", 26404)], "GBP", &[b(7, "2026-10-05", "Ravelin Garage", 25404), b(8, "2026-10-07", "Ravelin Garage", 26404)]);
        assert_eq!(v, [Match::Paper { doc: 8 }]);
    }

    #[test]
    fn contracts_cover_every_month_and_pay_comes_in() {
        let mut c = b(3, "2025-02-20", "Skylark Broadband", 3150);
        c.lasting = true;
        let mut p = b(4, "2026-11-30", "Pemberley Joinery Ltd", 235168);
        p.income = true;
        let v = pair(&[l("2026-10-02", "SKYLARK BROADBAND", 3150), l("2026-11-02", "SKYLARK BROADBAND", 3150), l("2026-11-28", "Pemberley Joinery", -235168)], "GBP", &[c, p]);
        assert_eq!(v, [Match::Paper { doc: 3 }, Match::Paper { doc: 3 }, Match::Paper { doc: 4 }]);
    }

    #[test]
    fn a_customer_number_is_as_good_as_a_name() {
        let mut x = b(5, "2026-10-14", "Stadtwerke", 8430);
        x.marks = vec!["44710932".into()];
        assert_eq!(pair(&[l("2026-11-03", "SEPA 4471 0932 SWM", 8430)], "GBP", &[x.clone()]), [Match::Paper { doc: 5 }]);
        // Another currency is never the same money.
        x.currency = "EUR".into();
        assert_eq!(pair(&[l("2026-11-03", "SEPA 4471 0932 SWM", 8430)], "GBP", &[x]), [Match::None]);
    }
}
