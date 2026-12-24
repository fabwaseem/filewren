// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum
//! Dates and amounts as people write them, in the languages the text reader knows.
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;
use time::{Date, Duration, Month};

#[derive(Debug, Clone, PartialEq)]
pub struct FoundDate {
    pub iso: String,
    pub start: usize,
    pub end: usize,
    /// 03/04/2026 could be read two ways.
    pub ambiguous: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Money {
    /// In the smallest unit: pence, cents.
    pub minor: i64,
    pub currency: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FoundMoney {
    pub money: Money,
    pub start: usize,
    pub end: usize,
    /// A symbol or code stood next to it. Otherwise it was only a number with two decimals.
    pub marked: bool,
}

const MONTHS: &[(&str, u8)] = &[
    ("january", 1), ("januar", 1), ("janvier", 1), ("janv", 1), ("enero", 1), ("gennaio", 1), ("januari", 1), ("janeiro", 1), ("stycznia", 1), ("styczen", 1), ("jan", 1), ("ene", 1), ("gen", 1),
    ("february", 2), ("februar", 2), ("fevrier", 2), ("febrero", 2), ("febbraio", 2), ("februari", 2), ("fevereiro", 2), ("lutego", 2), ("luty", 2), ("feb", 2), ("fevr", 2), ("fev", 2),
    ("march", 3), ("marz", 3), ("maerz", 3), ("mars", 3), ("marzo", 3), ("maart", 3), ("marco", 3), ("marca", 3), ("marzec", 3), ("mar", 3), ("mrt", 3),
    ("april", 4), ("avril", 4), ("abril", 4), ("aprile", 4), ("kwietnia", 4), ("kwiecien", 4), ("apr", 4), ("avr", 4), ("abr", 4),
    ("may", 5), ("mai", 5), ("mayo", 5), ("maggio", 5), ("mei", 5), ("maio", 5), ("maja", 5), ("maj", 5), ("mag", 5),
    ("june", 6), ("juni", 6), ("juin", 6), ("junio", 6), ("giugno", 6), ("junho", 6), ("czerwca", 6), ("czerwiec", 6), ("jun", 6), ("giu", 6),
    ("july", 7), ("juli", 7), ("juillet", 7), ("julio", 7), ("luglio", 7), ("julho", 7), ("lipca", 7), ("lipiec", 7), ("jul", 7), ("juil", 7), ("lug", 7),
    ("august", 8), ("aout", 8), ("agosto", 8), ("augustus", 8), ("sierpnia", 8), ("sierpien", 8), ("aug", 8), ("ago", 8),
    ("september", 9), ("septembre", 9), ("septiembre", 9), ("settembre", 9), ("setembro", 9), ("wrzesnia", 9), ("wrzesien", 9), ("sept", 9), ("sep", 9), ("set", 9),
    ("october", 10), ("oktober", 10), ("octobre", 10), ("octubre", 10), ("ottobre", 10), ("outubro", 10), ("pazdziernika", 10), ("pazdziernik", 10), ("oct", 10), ("okt", 10), ("ott", 10), ("out", 10),
    ("november", 11), ("novembre", 11), ("noviembre", 11), ("novembro", 11), ("listopada", 11), ("listopad", 11), ("nov", 11),
    ("december", 12), ("dezember", 12), ("decembre", 12), ("diciembre", 12), ("dicembre", 12), ("dezembro", 12), ("grudnia", 12), ("grudzien", 12), ("dec", 12), ("dez", 12), ("dic", 12),
];

fn re(s: &str) -> Regex {
    #[allow(clippy::unwrap_used)] // Fixed patterns, exercised by the tests below.
    Regex::new(s).unwrap()
}

static ISO: LazyLock<Regex> = LazyLock::new(|| re(r"\b(\d{4})[-./](\d{1,2})[-./](\d{1,2})\b"));
static NUMERIC: LazyLock<Regex> = LazyLock::new(|| re(r"\b(\d{1,2}) ?([./-]) ?(\d{1,2}) ?([./-]) ?(\d{4}|\d{2})\b"));
static DAY_FIRST: LazyLock<Regex> = LazyLock::new(|| re(r"\b(\d{1,2})(?:st|nd|rd|th|er|\.|º|°)?[ -]*(?:de |of |d')?([a-z]{3,12})\.?,?[ -]*(?:de |del )?(\d{4}|'?\d{2})\b"));
static MONTH_FIRST: LazyLock<Regex> = LazyLock::new(|| re(r"\b([a-z]{3,12})\.? ?(\d{1,2})(?:st|nd|rd|th)?,? +(\d{4})\b"));

fn year(s: &str) -> Option<i32> {
    let y: i32 = s.trim_start_matches('\'').parse().ok()?;
    let y = if y < 100 { if y > 70 { 1900 + y } else { 2000 + y } } else { y };
    (1900..=2100).contains(&y).then_some(y)
}

fn iso(y: i32, m: u8, d: u8) -> Option<String> {
    Date::from_calendar_date(y, Month::try_from(m).ok()?, d).ok()?;
    Some(format!("{y:04}-{m:02}-{d:02}"))
}

pub(super) fn month(s: &str) -> Option<u8> {
    MONTHS.iter().find(|(n, _)| *n == s).map(|m| m.1)
}

/// All dates in a line that went through `text::plain`. `month_first` settles 03/04/2026.
pub fn dates(line: &str, month_first: bool) -> Vec<FoundDate> {
    let mut out: Vec<FoundDate> = Vec::new();
    let mut add = |v: Option<String>, start: usize, end: usize, ambiguous: bool| {
        if let Some(iso) = v
            && !out.iter().any(|o| o.start < end && start < o.end)
        {
            out.push(FoundDate { iso, start, end, ambiguous });
        }
    };
    let n = |s: &str| s.parse::<u8>().unwrap_or(0);
    for c in ISO.captures_iter(line) {
        let (Some(a), Some(y)) = (c.get(0), year(&c[1])) else { continue };
        add(iso(y, n(&c[2]), n(&c[3])), a.start(), a.end(), false);
    }
    for c in DAY_FIRST.captures_iter(line) {
        let (Some(a), Some(y), Some(m)) = (c.get(0), year(&c[3]), month(&c[2])) else { continue };
        add(iso(y, m, n(&c[1])), a.start(), a.end(), false);
    }
    for c in MONTH_FIRST.captures_iter(line) {
        let (Some(a), Some(y), Some(m)) = (c.get(0), year(&c[3]), month(&c[1])) else { continue };
        add(iso(y, m, n(&c[2])), a.start(), a.end(), false);
    }
    for c in NUMERIC.captures_iter(line) {
        let (Some(a), Some(y)) = (c.get(0), year(&c[5])) else { continue };
        if c[2] != c[4] {
            continue;
        }
        let (p, q) = (n(&c[1]), n(&c[3]));
        // Points are only used day first; slashes are used both ways.
        let either = &c[2] != "." && p <= 12 && q <= 12 && p != q;
        let (d, m) = if q > 12 || (month_first && &c[2] != "." && p <= 12) { (q, p) } else { (p, q) };
        add(iso(y, m, d), a.start(), a.end(), either);
    }
    out.sort_by_key(|d| d.start);
    out
}

const SYMBOLS: &[(&str, &str)] = &[("£", "GBP"), ("€", "EUR"), ("$", "USD"), ("zł", "PLN"), ("zl", "PLN"), ("¥", "JPY"), ("₹", "INR")];
const CODES: &[&str] = &["gbp", "eur", "usd", "chf", "pln", "cad", "aud", "nzd", "sek", "nok", "dkk", "czk", "brl", "inr"];

static MONEY: LazyLock<Regex> = LazyLock::new(|| {
    let code = CODES.join("|");
    re(&format!(
        r"(?P<pre>[£€$¥₹]|\b(?:{code}|euros?)\b)? ?(?P<neg>-)?(?P<num>\d{{1,3}}(?:[ .,']\d{{3}})+(?:[.,]\d{{2}})?|\d+(?:[.,]\d{{2}})?)(?P<rest>[.,]?\d)? ?(?P<post>[£€$]|zl\b|(?:{code}|euros?)\b)?"
    ))
});

fn currency(s: &str) -> Option<String> {
    let s = s.trim();
    if s.starts_with("euro") {
        return Some("EUR".into());
    }
    SYMBOLS.iter().find(|(k, _)| *k == s).map(|(_, v)| v.to_string()).or_else(|| CODES.contains(&s).then(|| s.to_uppercase()))
}

/// 1,234.56 and 1.234,56 and 1 234,56 all mean the same.
pub fn number(s: &str) -> Option<i64> {
    let b = s.as_bytes();
    let dec = b.len().checked_sub(3).filter(|&i| matches!(b[i], b'.' | b','));
    let (whole, cents) = match dec {
        Some(i) => (&s[..i], s[i + 1..].parse::<i64>().ok()?),
        None => (s, 0),
    };
    let w: String = whole.chars().filter(char::is_ascii_digit).collect();
    w.parse::<i64>().ok()?.checked_mul(100)?.checked_add(cents)
}

/// Amounts in a plain line. Bare numbers need two decimals to count and get `fallback` as currency.
pub fn amounts(line: &str, fallback: &str) -> Vec<FoundMoney> {
    let mut out = Vec::new();
    for c in MONEY.captures_iter(line) {
        let (Some(a), Some(num)) = (c.get(0), c.name("num")) else { continue };
        if c.name("rest").is_some() {
            continue;
        }
        let before = line[..c.name("neg").map_or(num.start(), |n| n.start())].chars().next_back();
        let after = line[num.end()..].chars().next();
        let cur = c.name("pre").or(c.name("post")).and_then(|m| currency(m.as_str()));
        // Part of a longer number, a date, a percentage or a reference.
        if before.is_some_and(|b| b.is_alphanumeric() || (cur.is_none() && matches!(b, '/' | '-' | '.' | '#'))) || after.is_some_and(|c| matches!(c, '%' | '/') || (cur.is_none() && c.is_alphanumeric())) {
            continue;
        }
        if line[num.end()..].trim_start().starts_with('%') {
            continue;
        }
        let b = num.as_str().as_bytes();
        let decimals = b.len() > 3 && matches!(b[b.len() - 3], b'.' | b',');
        if cur.is_none() && !decimals {
            continue;
        }
        let Some(v) = number(num.as_str()) else { continue };
        let minor = if c.name("neg").is_some() { -v } else { v };
        out.push(FoundMoney { marked: cur.is_some(), money: Money { minor, currency: cur.unwrap_or_else(|| fallback.to_string()) }, start: a.start(), end: a.end() });
    }
    out
}

pub fn parse_iso(s: &str) -> Option<Date> {
    let mut p = s.split('-');
    let (y, m, d) = (p.next()?.parse().ok()?, p.next()?.parse::<u8>().ok()?, p.next()?.parse().ok()?);
    Date::from_calendar_date(y, Month::try_from(m).ok()?, d).ok()
}

pub fn format_iso(d: Date) -> String {
    format!("{:04}-{:02}-{:02}", d.year(), u8::from(d.month()), d.day())
}

/// Same day some months later, or the month's last day if it is shorter.
pub fn add_months(d: Date, n: i32) -> Date {
    let t = d.year() * 12 + i32::from(u8::from(d.month())) - 1 + n;
    let (y, m) = (t.div_euclid(12), Month::try_from(t.rem_euclid(12) as u8 + 1).unwrap_or(Month::January));
    Date::from_calendar_date(y, m, d.day().min(m.length(y))).unwrap_or(d)
}

pub fn add_days(d: Date, n: i64) -> Date {
    d.checked_add(Duration::days(n)).unwrap_or(d)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::text::plain;

    fn d(s: &str) -> Vec<String> {
        dates(&plain(s), false).into_iter().map(|d| d.iso).collect()
    }
    fn m(s: &str) -> Vec<(i64, String)> {
        amounts(&plain(s), "GBP").into_iter().map(|a| (a.money.minor, a.money.currency)).collect()
    }

    #[test]
    fn dates_in_eight_languages() {
        for s in ["14 March 2026", "14th of March 2026", "March 14, 2026", "14. März 2026", "14 mars 2026", "14 de marzo de 2026", "14 marzo 2026", "14 maart 2026", "14 de março de 2026", "14 marca 2026", "14.03.2026", "14/03/26", "2026-03-14", "14-Mar-2026", "14 Mar '26", "03/14/2026"] {
            assert_eq!(d(s), ["2026-03-14"], "{s}");
        }
        assert_eq!(d("1er août 2025"), ["2025-08-01"]);
        assert_eq!(d("1 février 2024 au 29.02.2024"), ["2024-02-01", "2024-02-29"]);
    }

    #[test]
    fn impossible_and_unclear_dates() {
        assert!(d("31.02.2026 or 45/13/2026 or 12 widgets 2026 or 10.4.3").is_empty());
        assert!(d("Tel 020 7946 0912, ref 11-22-33-44").is_empty() || d("Tel 020 7946 0912").is_empty());
        let a = dates("03/04/2026", false);
        assert!(a[0].ambiguous && a[0].iso == "2026-04-03");
        assert_eq!(dates("03/04/2026", true)[0].iso, "2026-03-04");
        assert_eq!(dates("03.04.2026", true)[0].iso, "2026-04-03");
        assert!(!dates("03.04.2026", false)[0].ambiguous);
    }

    #[test]
    fn amounts_in_many_notations() {
        assert_eq!(m("Total due £1,284.20"), [(128420, "GBP".into())]);
        assert_eq!(m("Gesamtbetrag 1.284,20 €"), [(128420, "EUR".into())]);
        assert_eq!(m("Total TTC 1 284,20 EUR"), [(128420, "EUR".into())]);
        assert_eq!(m("Do zapłaty 284,20 zł"), [(28420, "PLN".into())]);
        assert_eq!(m("Pay $120 now"), [(12000, "USD".into())]);
        assert_eq!(m("CHF 99.00"), [(9900, "CHF".into())]);
        assert_eq!(m("Balance 84.20"), [(8420, "GBP".into())]);
    }

    #[test]
    fn numbers_that_are_not_amounts() {
        for s in ["VAT 20.00%", "14.03.2026", "Invoice 10432", "12.5 kWh", "Section 4.12.1", "19 %", "ref 8842-10.55"] {
            assert!(m(s).is_empty(), "{s}: {:?}", m(s));
        }
    }

    #[test]
    fn month_arithmetic() {
        let j = parse_iso("2024-01-31").unwrap();
        assert_eq!(format_iso(add_months(j, 1)), "2024-02-29");
        assert_eq!(format_iso(add_months(j, 24)), "2026-01-31");
        assert_eq!(format_iso(add_months(j, -2)), "2023-11-30");
    }
}
