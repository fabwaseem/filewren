// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum
//! Reading a bank statement line by line, and proving that it was read right: what was there before, plus
//! what came in, minus what went out, has to be what the bank says is left.
use super::parse::{self, add_days, format_iso, parse_iso};
use super::text::{Word, plain};
use regex::Regex;
use serde::Serialize;
use std::sync::LazyLock;
use time::{Date, Month};

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Line {
    pub date: String,
    pub text: String,
    /// Money that left the account.
    pub out: bool,
    pub minor: i64,
    pub balance: Option<i64>,
    pub page: u32,
    pub at: [f32; 4],
}

#[derive(Debug, Clone, PartialEq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Statement {
    pub lines: Vec<Line>,
    pub currency: String,
    pub opening: Option<i64>,
    pub closing: Option<i64>,
    /// What the lines come to, less what the bank says. Zero when everything was read right.
    pub off: Option<i64>,
}

struct Row {
    page: u32,
    raw: String,
    plain: String,
    /// Where each word starts in `plain`, and its left and right edge on the page.
    spots: Vec<(usize, f32, f32)>,
    at: [f32; 4],
}

/// Words on one height, however the page text was cut into lines. Tables often come column by column.
fn rows(pages: &[Vec<Word>]) -> Vec<Row> {
    let mut out = Vec::new();
    for (p, words) in pages.iter().enumerate() {
        let mut v: Vec<&Word> = words.iter().filter(|w| !w.text.trim().is_empty()).collect();
        v.sort_by(|a, b| (a.y + a.h / 2.0).total_cmp(&(b.y + b.h / 2.0)));
        let mut lines: Vec<(f32, Vec<&Word>)> = Vec::new();
        for w in v {
            let mid = w.y + w.h / 2.0;
            match lines.last_mut() {
                Some((m, l)) if (mid - *m).abs() < w.h.max(0.004) * 0.6 => {
                    l.push(w);
                    *m += (mid - *m) / l.len() as f32;
                }
                _ => lines.push((mid, vec![w])),
            }
        }
        for (_, mut l) in lines {
            l.sort_by(|a, b| a.x.total_cmp(&b.x));
            let (mut raw, mut text, mut spots) = (String::new(), String::new(), Vec::new());
            for w in &l {
                if !raw.is_empty() {
                    raw.push(' ');
                    text.push(' ');
                }
                spots.push((text.len(), w.x, w.x + w.w));
                raw.push_str(&w.text);
                text.push_str(&plain(&w.text));
            }
            let x0 = l.iter().map(|w| w.x).fold(1.0, f32::min);
            let x1 = l.iter().map(|w| w.x + w.w).fold(0.0, f32::max);
            let y0 = l.iter().map(|w| w.y).fold(1.0, f32::min);
            let y1 = l.iter().map(|w| w.y + w.h).fold(0.0, f32::max);
            out.push(Row { page: p as u32, raw, plain: text, spots, at: [x0, y0, x1 - x0, y1 - y0] });
        }
    }
    out
}

impl Row {
    /// Left and right edge of the words between two places in the text.
    fn edges(&self, from: usize, to: usize) -> (f32, f32) {
        let end = |i: usize| self.spots.get(i + 1).map_or(self.plain.len(), |s| s.0.saturating_sub(1));
        let hit: Vec<&(usize, f32, f32)> = self.spots.iter().enumerate().filter(|(i, s)| s.0 < to && end(*i) > from).map(|x| x.1).collect();
        (hit.iter().map(|s| s.1).fold(1.0, f32::min), hit.iter().map(|s| s.2).fold(0.0, f32::max))
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Column {
    Out,
    In,
    Balance,
    Amount,
}

const HEADS: &[(Column, &[&str])] = &[
    (Column::Balance, &["balance", "saldo", "kontostand", "solde", "saldi"]),
    (Column::Out, &["money out", "paid out", "payments out", "withdrawals", "withdrawn", "debits", "debit", "out", "soll", "belastung", "lastschrift", "debe", "cargos", "cargo", "addebiti", "dare", "af", "uitgaven", "wydatki", "obciazenia"]),
    (Column::In, &["money in", "paid in", "payments in", "deposits", "credits", "credit", "in", "haben", "gutschrift", "haber", "abonos", "abono", "accrediti", "avere", "bij", "inkomsten", "wplywy", "uznania"]),
    (Column::Amount, &["amount", "betrag", "umsatz", "montant", "importe", "importo", "bedrag", "valor", "kwota"]),
];
const OPENING: &[&str] = &["opening balance", "balance brought forward", "brought forward", "previous balance", "start balance", "starting balance", "alter kontostand", "alter saldo", "anfangssaldo", "ancien solde", "solde precedent", "solde initial", "saldo anterior", "saldo inicial", "saldo iniziale", "beginsaldo", "vorig saldo", "saldo poczatkowe"];
const CLOSING: &[&str] = &["closing balance", "balance carried forward", "carried forward", "new balance", "end balance", "ending balance", "neuer kontostand", "neuer saldo", "endsaldo", "nouveau solde", "solde final", "saldo final", "saldo finale", "eindsaldo", "nieuw saldo", "saldo koncowe", "balance"];
const TOTALS: &[&str] = &["total", "totals", "sum", "summe", "sous-total", "totale", "totaal", "razem"];

fn has(line: &str, phrase: &str) -> Option<usize> {
    let ok = |c: Option<char>| c.is_none_or(|c| !c.is_alphanumeric());
    line.match_indices(phrase).find(|(i, _)| ok(line[..*i].chars().next_back()) && ok(line[i + phrase.len()..].chars().next())).map(|m| m.0)
}

fn heads(r: &Row) -> Vec<(Column, f32, f32)> {
    let mut v: Vec<(Column, f32, f32)> = Vec::new();
    for (c, words) in HEADS {
        if let Some((i, w)) = words.iter().find_map(|w| has(&r.plain, w).map(|i| (i, *w))) {
            let (a, b) = r.edges(i, i + w.len());
            // "Credit" alone also names a kind of card, so a column needs its own place.
            if !v.iter().any(|x| (x.1 - a).abs() < 0.01) {
                v.push((*c, a, b));
            }
        }
    }
    v
}

static WORDED: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"^(\d{1,2})(?:st|nd|rd|th|\.)?[ -]*([a-z]{3,12})\.?(?:[ ,-]+(\d{4}|\d{2})\b)?").ok());
static NUMBERS: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"^(\d{1,2})([./-])(\d{1,2})(?:[./-](\d{4}|\d{2})\b|\.|\b)").ok());
static ISO: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"^(\d{4})-(\d{2})-(\d{2})\b").ok());

/// The date at the start of a line, and where the rest begins. Statements often leave the year out.
fn lead_date(s: &str, by: Date, month_first: bool) -> Option<(Date, usize)> {
    let full = |y: &str| y.parse::<i32>().ok().map(|y| if y < 100 { 2000 + y } else { y });
    let make = |y: Option<i32>, m: u8, d: u8| -> Option<Date> {
        let month = Month::try_from(m).ok()?;
        match y {
            Some(y) => Date::from_calendar_date(y, month, d).ok(),
            // The latest such day that is not after the statement.
            None => (0..2).filter_map(|b| Date::from_calendar_date(by.year() - b, month, d).ok()).find(|x| *x <= add_days(by, 3)),
        }
    };
    if let Some(c) = ISO.as_ref()?.captures(s) {
        return Some((make(c[1].parse().ok(), c[2].parse().ok()?, c[3].parse().ok()?)?, c[0].len()));
    }
    if let Some(c) = WORDED.as_ref()?.captures(s)
        && let Some(m) = parse::month(&c[2])
    {
        let mut end = c[0].len();
        let mut year = c.get(3).map(|y| y.as_str());
        // In "17 nov 29.00" the 29 is money.
        if year.is_some_and(|y| y.len() == 2) && s[end..].starts_with(['.', ',']) {
            year = None;
            end = c.get(3).map_or(end, |y| y.start());
        }
        return Some((make(year.and_then(full), m, c[1].parse().ok()?)?, end));
    }
    let c = NUMBERS.as_ref()?.captures(s)?;
    let (a, b): (u8, u8) = (c[1].parse().ok()?, c[3].parse().ok()?);
    let (d, m) = if b > 12 || (month_first && &c[2] == "/" && a <= 12) { (b, a) } else { (a, b) };
    // "12.50" is a price, not the twelfth of a month that does not exist.
    let y = c.get(4).map(|y| y.as_str());
    if y.is_none() && &c[2] == "." && !c[0].ends_with('.') {
        return None;
    }
    Some((make(y.and_then(full), m, d)?, c[0].len()))
}

/// `by` is the date of the statement.
pub fn read(pages: &[Vec<Word>], by: &str, fallback: &str, month_first: bool) -> Statement {
    let Some(by) = parse_iso(by) else { return Statement::default() };
    let mut st = Statement { currency: fallback.to_string(), ..Default::default() };
    let mut cols: Vec<(Column, f32, f32)> = Vec::new();
    let mut day: Option<Date> = None;
    let mut last_text: Option<(u32, f32)> = None;
    // Lines whose direction nobody has said yet.
    let mut open: Vec<usize> = Vec::new();
    let mut lead: Option<i64> = None;
    for r in rows(pages) {
        let found = parse::amounts(&r.plain, "");
        if found.is_empty() {
            let h = heads(&r);
            if h.len() >= 2 {
                cols = h;
                last_text = None;
                continue;
            }
            // The rest of a description, right under its line.
            if let (Some((p, y)), Some(l)) = (last_text, st.lines.last_mut())
                && p == r.page
                && r.at[1] - y < 0.032
                && r.plain.len() > 2
                && lead_date(&r.plain, by, month_first).is_none()
                && l.text.len() < 140
            {
                l.text.push(' ');
                l.text.push_str(&r.raw);
                last_text = Some((p, r.at[1]));
            }
            continue;
        }
        if let Some(m) = found.iter().find(|m| m.marked && !m.money.currency.is_empty()) {
            st.currency = m.money.currency.clone();
        }
        let mut start = 0;
        if let Some((d, end)) = lead_date(&r.plain, by, month_first) {
            day = Some(d);
            start = end;
            // A second date is the day it counts from.
            let rest = r.plain[start..].len() - r.plain[start..].trim_start().len();
            if let Some((_, e)) = lead_date(&r.plain[start + rest..], by, month_first) {
                start += rest + e;
            }
        }
        let found: Vec<&parse::FoundMoney> = found.iter().filter(|m| m.start >= start).collect();
        let Some(first) = found.first() else { continue };
        let words = r.plain[start..first.start].trim();
        let col = |m: &parse::FoundMoney| -> Option<Column> {
            let (a, b) = r.edges(m.start, m.end);
            let far = |c: &(Column, f32, f32)| (c.2 - b).abs().min((c.1 - a).abs()).min(((c.1 + c.2) / 2.0 - (a + b) / 2.0).abs());
            cols.iter().min_by(|x, y| far(x).total_cmp(&far(y))).filter(|c| far(c) < 0.09).map(|c| c.0)
        };
        let value = |m: &parse::FoundMoney| -> (i64, Option<bool>) {
            let before = r.plain[..m.start].trim_end().chars().next_back();
            let after = r.plain[m.end..].trim_start();
            let word = after.split(|c: char| !c.is_alphabetic()).next().unwrap_or("");
            let out = if m.money.minor < 0 || (before == Some('-') && r.plain[..m.start].ends_with('-')) || after.starts_with('-') || matches!(word, "s" | "dr" | "d") {
                Some(true)
            } else if (before == Some('+') && r.plain[..m.start].ends_with('+')) || after.starts_with('+') || matches!(word, "h" | "cr" | "c") {
                Some(false)
            } else {
                None
            };
            (m.money.minor.abs(), out)
        };
        let signed = |m: &parse::FoundMoney| { let (v, out) = value(m); if out == Some(true) { -v } else { v } };
        let last = found[found.len() - 1];
        if OPENING.iter().any(|w| has(words, w).is_some()) {
            lead = Some(signed(last));
            st.opening = st.opening.or(lead);
            continue;
        }
        if CLOSING.iter().any(|w| words.starts_with(w)) {
            st.closing = Some(signed(last));
            last_text = None;
            continue;
        }
        if TOTALS.iter().any(|w| words.starts_with(w)) || words.chars().filter(|c| c.is_alphabetic()).count() < 2 {
            last_text = None;
            continue;
        }
        let Some(d) = day else { continue };
        let balance = if found.len() > 1 && (cols.is_empty() || col(last) == Some(Column::Balance)) { Some(signed(last)) } else { None };
        let paid: Vec<&&parse::FoundMoney> = found.iter().take(if balance.is_some() { found.len() - 1 } else { found.len() }).collect();
        // With columns, the amount stands in one of them; other numbers belong to the description.
        let Some(m) = paid.iter().rev().find(|m| matches!(col(m), Some(Column::Out | Column::In | Column::Amount))).or(paid.last()) else { continue };
        let (minor, sign) = value(m);
        if minor == 0 {
            continue;
        }
        let said = match col(m) {
            Some(Column::Out) => Some(sign != Some(false)),
            Some(Column::In) => Some(sign == Some(true)),
            _ => sign,
        };
        // With columns, a description may hold amounts of its own.
        let stop = m.start + r.plain[m.start..].len() - r.plain[m.start..].trim_start().len();
        let from = r.spots.iter().position(|s| s.0 >= start && s.0 < stop).unwrap_or(0);
        // The word the amount begins in, sign and all, is not part of the text.
        let to = r.spots.iter().rposition(|s| s.0 <= stop).unwrap_or(0);
        let text = r.raw.split(' ').skip(from).take(to.saturating_sub(from)).collect::<Vec<_>>().join(" ").trim_matches(|c: char| c.is_whitespace() || "-+£€$|".contains(c)).to_string();
        // The balance knows the direction even where the page does not say.
        let known = match (lead, balance) {
            (Some(a), Some(b)) if open.is_empty() && a - minor == b => Some(true),
            (Some(a), Some(b)) if open.is_empty() && a + minor == b => Some(false),
            _ => said,
        };
        st.lines.push(Line { date: format_iso(d), text, out: known.unwrap_or(true), minor, balance, page: r.page, at: r.at });
        if known.is_none() {
            open.push(st.lines.len() - 1);
        }
        if let Some(b) = balance {
            if let (Some(a), [one]) = (lead, open.as_slice()) {
                let rest: i64 = st.lines.iter().enumerate().skip_while(|(i, _)| i < one).filter(|(i, _)| i != one).map(|(_, l)| if l.out { -l.minor } else { l.minor }).sum();
                let want = b - a - rest;
                if want.abs() == st.lines[*one].minor {
                    st.lines[*one].out = want < 0;
                }
            }
            open.clear();
            lead = Some(b);
        } else if let (Some(a), Some(out)) = (lead, known) {
            lead = Some(if out { a - minor } else { a + minor });
        }
        last_text = Some((r.page, r.at[1]));
    }
    let closing = st.closing.or_else(|| st.lines.iter().rev().find_map(|l| l.balance));
    if let (Some(a), Some(b)) = (st.opening, closing) {
        st.off = Some(a + st.lines.iter().map(|l| if l.out { -l.minor } else { l.minor }).sum::<i64>() - b);
        st.closing = Some(b);
    }
    st
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Columns are given as `x:text`, cells parted by `|`.
    fn page(s: &str) -> Vec<Word> {
        s.lines()
            .enumerate()
            .flat_map(|(i, l)| {
                l.split('|')
                    .enumerate()
                    .flat_map(move |(n, cell)| {
                        let (x, t) = cell.trim().split_once(':').and_then(|(x, t)| Some((x.parse::<f32>().ok()? / 100.0, t))).unwrap_or((0.08, cell.trim()));
                        t.split_whitespace().enumerate().map(move |(j, w)| Word { text: w.into(), x: x + j as f32 * 0.035, y: 0.05 + i as f32 * 0.03, w: 0.03, h: 0.012, conf: 95, line: (n * 100 + i) as u32 }).collect::<Vec<_>>()
                    })
                    .collect::<Vec<_>>()
            })
            .collect()
    }
    fn show(s: &Statement) -> Vec<(&str, &str, bool, i64)> {
        s.lines.iter().map(|l| (l.date.as_str(), l.text.as_str(), l.out, l.minor)).collect()
    }

    #[test]
    fn columns_and_a_running_balance() {
        let s = read(&[page("Kingsmere Savings Bank\n8:Date|20:Details|60:Out|73:In|86:Balance\n20:Opening balance|86:£1,000.00\n8:03 Nov|20:Tarnbrook Water|60:£58.72|86:£941.28\n20:Direct Debit 4471\n8:07 Nov|20:Heliotrope Energy|60:£88.75|86:£852.53\n8:28 Nov|20:Pemberley Joinery|73:£2,351.68|86:£3,204.21\n20:Closing balance|86:£3,204.21")], "2026-11-30", "GBP", false);
        assert_eq!(show(&s), [("2026-11-03", "Tarnbrook Water Direct Debit 4471", true, 5872), ("2026-11-07", "Heliotrope Energy", true, 8875), ("2026-11-28", "Pemberley Joinery", false, 235168)]);
        assert_eq!((s.opening, s.closing, s.off), (Some(100000), Some(320421), Some(0)));
    }

    #[test]
    fn a_misread_amount_does_not_go_unnoticed() {
        let s = read(&[page("8:Date|20:Details|60:Out|73:In|86:Balance\n20:Opening balance|86:£1,000.00\n8:03 Nov|20:Tarnbrook Water|60:£53.72\n20:Closing balance|86:£941.28")], "2026-11-30", "GBP", false);
        assert_eq!(s.off, Some(500));
    }

    #[test]
    fn german_with_signs_and_two_dates() {
        let s = read(&[page("8:Buchung|20:Verwendungszweck|80:Betrag EUR\n8:Alter Kontostand|80:1.250,00\n8:02.01. 02.01.|24:Miete Januar|80:-650,00\n8:05.01. 05.01.|24:Gehalt|80:+2.100,00\n8:Neuer Kontostand|80:2.700,00")], "2026-01-31", "EUR", false);
        assert_eq!(show(&s), [("2026-01-02", "Miete Januar", true, 65000), ("2026-01-05", "Gehalt", false, 210000)]);
        assert_eq!((s.currency.as_str(), s.off), ("EUR", Some(0)));
    }

    #[test]
    fn the_balance_tells_the_direction() {
        let s = read(&[page("20:Brought forward|86:500.00\n8:28 Dec|20:Transfer A Quill|60:120.00|86:620.00\n8:03 Jan|20:Gym|60:29.00|86:591.00")], "2027-01-10", "GBP", false);
        assert_eq!(show(&s), [("2026-12-28", "Transfer A Quill", false, 12000), ("2027-01-03", "Gym", true, 2900)]);
        assert_eq!(s.off, Some(0));
    }

    #[test]
    fn dates_and_prices_are_told_apart() {
        let by = parse_iso("2026-11-30").unwrap();
        let d = |s: &str| lead_date(s, by, false).map(|x| (format_iso(x.0), x.1));
        assert_eq!(d("17 nov 29.00"), Some(("2026-11-17".into(), 7)));
        assert_eq!(d("17 nov 26 gym"), Some(("2026-11-17".into(), 9)));
        assert_eq!(d("03/12/2025 rent"), Some(("2025-12-03".into(), 10)));
        assert_eq!(d("12.50 fee"), None);
        assert_eq!(d("24 dec shop"), Some(("2025-12-24".into(), 6)));
        assert_eq!(d("31 february"), None);
    }

    #[test]
    fn letters_are_not_statements() {
        assert!(read(&[page("Dear customer\nyour bill of 3 May\nTotal £20.00")], "2026-11-30", "GBP", false).lines.is_empty());
        assert_eq!(read(&[], "", "GBP", false), Statement::default());
    }
}
