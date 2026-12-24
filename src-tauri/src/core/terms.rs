// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum
//! The small print that costs money: customer numbers, invoice numbers, how long a contract runs and how much
//! notice it wants. Guesses, like everything read from a page, each with its words and their place.
use super::extract::{Guess, Line, guess, has};
use super::parse::{self, add_days, add_months, format_iso, parse_iso};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

/// Raised when this file learns something new, so that older papers are read again.
pub const VERSION: u32 = 1;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Terms {
    pub v: u32,
    /// Customer, account, policy or contract number.
    pub reference: Option<Guess<String>>,
    pub invoice: Option<Guess<String>>,
    /// Days of notice, months counted as negative numbers of months. See `Notice`.
    pub notice: Option<Guess<Notice>>,
    /// The day it runs out, worked out from a start and a length.
    pub ends: Option<Guess<String>>,
    /// The words that say it goes on by itself.
    pub renews: Option<Guess<String>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Notice {
    pub months: i32,
    pub days: i64,
}

impl Notice {
    /// The last day to give notice for something that ends on `end`.
    pub fn before(self, end: &str) -> Option<String> {
        Some(format_iso(add_days(add_months(parse_iso(end)?, -self.months), -self.days)))
    }
}

fn re(s: &str) -> Regex {
    #[allow(clippy::unwrap_used)] // Fixed patterns, exercised by the tests below.
    Regex::new(s).unwrap()
}

const NUM: &str = r"(\d{1,3}|an?|one|two|three|four|six|twelve|eighteen|twenty-four|ein(?:em|er|en)?|zwei|drei|vier|sechs|zwolf|une?|deux|trois|quatre|douze|uno?|dos|tres|cuatro|doce|due|tre|quattro|dodici|een|twee|drie|vier|twaalf)";
const UNIT: &str = r"(days?|weeks?|months?|years?|tag(?:en|e)?|wochen?|monat(?:en|e|s)?|jahre?n?|jours?|semaines?|mois|ans?|annees?|dias?|semanas?|mes(?:es)?|anos?|giorni|settimane|mes[ei]|ann[oi]|dagen|weken|maand(?:en)?|jaar)";

static REFERENCE: LazyLock<Regex> = LazyLock::new(|| {
    re(r"\b(customer|account|contract|policy|certificate|employee|member(?:ship)?|taxpayer|client|kunden|vertrags|konto|versicherungs|mitglieds|police|steuer|numero de (?:client|contrat|compte)|n(?:o|°) (?:client|contrat)|numero de (?:cliente|contrato|cuenta)|codice cliente|numero cliente|klant|polis|contract)[ -]?(?:number|no|nr|nummer|reference|ref|id)?\b\.?[ :#]*((?:[a-z]{0,5}[ /-]?)?\d[a-z0-9]*(?:[ /.-]\d[a-z0-9]*){0,5})")
});
static INVOICE: LazyLock<Regex> = LazyLock::new(|| {
    re(r"\b(invoice|bill|rechnungs?|facture|factura|fattura|factuur|fatura|faktura|receipt)[ -]?(?:number|no|nr|nummer|numero|n°|n\.|id|#)?\.?[ :#]*((?:[a-z]{1,5}[ /-]?)?\d[a-z0-9]*(?:[/.-][a-z0-9]+){0,4})")
});
static NOTICE: LazyLock<[Regex; 3]> = LazyLock::new(|| {
    [
        re(&format!(r"\b{NUM}[ -]{UNIT}(?:'s?|s'?)? (?:written |prior )?notice\b")),
        re(&format!(r"\b(?:notice(?: period)?|kundigungsfrist|frist zur kundigung|preavis|preaviso|periodo de preaviso|preavviso|opzegtermijn)\b(?: (?:is|of|von|betragt|de|di|van|est de|es de|e di|required))*:? ?(?:d')?{NUM} {UNIT}\b")),
        re(&format!(r"\bmit (?:einer )?frist von {NUM} {UNIT}\b")),
    ]
});
static LENGTH: LazyLock<[Regex; 2]> = LazyLock::new(|| {
    [
        re(&format!(r"\b(?:minimum term|contract term|term|contract length|contract runs|duration|for(?: a (?:fixed )?term of)?|laufzeit|vertragslaufzeit|mindestlaufzeit|duree(?: du contrat)?|pour une duree de|duracion|durata|looptijd)(?: (?:of|is|von|betragt|de|di|van))*:? ?{NUM} {UNIT}\b")),
        re(&format!(r"\b{NUM}[ -]{UNIT} (?:contract|minimum term|agreement|vertrag)\b")),
    ]
});
const RENEWS: &[&str] = &["renews automatically", "renew automatically", "automatically renew", "automatically renews", "automatic renewal", "verlangert sich automatisch", "verlangert sich um", "stillschweigend", "tacite reconduction", "reconduit tacitement", "renouvele automatiquement", "prorroga automaticamente", "renovacion automatica", "rinnovo automatico", "rinnova tacitamente", "tacito rinnovo", "stilzwijgend verlengd", "automatisch verlengd"];
const STARTS: &[&str] = &["start of contract", "contract start", "start date", "starts on", "start of cover", "from", "begins on", "beginning", "commencing", "vertragsbeginn", "beginn", "ab dem", "a compter du", "date de debut", "inicio", "inizio", "ingangsdatum"];

fn count(s: &str) -> Option<i32> {
    Some(match s {
        "a" | "an" | "one" | "ein" | "einem" | "einer" | "einen" | "un" | "une" | "uno" | "een" => 1,
        "two" | "zwei" | "deux" | "dos" | "due" | "twee" => 2,
        "three" | "drei" | "trois" | "tres" | "tre" | "drie" => 3,
        "four" | "vier" | "quatre" | "cuatro" | "quattro" => 4,
        "six" | "sechs" => 6,
        "twelve" | "zwolf" | "douze" | "doce" | "dodici" | "twaalf" => 12,
        "eighteen" => 18,
        "twenty-four" => 24,
        n => n.parse().ok()?,
    })
}

/// Months and days in "six weeks" or "3 Monate".
fn span(n: &str, unit: &str) -> Option<Notice> {
    let n = count(n).filter(|n| *n > 0)?;
    let starts = |v: &[&str]| v.iter().any(|p| unit.starts_with(p));
    let s = if starts(&["day", "tag", "jour", "dia", "giorn", "dag"]) {
        Notice { months: 0, days: n.into() }
    } else if starts(&["week", "woche", "semaine", "semana", "settiman", "weken"]) {
        Notice { months: 0, days: i64::from(n) * 7 }
    } else if starts(&["month", "monat", "mois", "mes", "maand"]) {
        Notice { months: n, days: 0 }
    } else {
        Notice { months: n.checked_mul(12)?, days: 0 }
    };
    (s.months <= 120 && s.days <= 400).then_some(s)
}

/// Letters and digits only, so "4471 0932" and "44710932" are the same number.
pub fn bare(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_uppercase).collect()
}

pub(super) fn read(ls: &[Line], month_first: bool) -> Terms {
    let mut t = Terms { v: VERSION, ..Default::default() };
    for (i, l) in ls.iter().enumerate() {
        // Sentences run on to the next line. The place shown is where they begin.
        let both = match ls.get(i + 1).filter(|n| n.page == l.page) {
            Some(n) => format!("{} {}", l.plain, n.plain),
            None => l.plain.clone(),
        };
        let here = |at: usize| at < l.plain.len();
        let digits = |s: &str| s.chars().filter(char::is_ascii_digit).count();
        if t.reference.is_none()
            && let Some(c) = REFERENCE.captures(&l.plain)
            && let (Some(label), Some(m)) = (c.get(1), c.get(2))
            && digits(m.as_str()) >= 4
            && parse::dates(m.as_str(), month_first).is_empty()
        {
            t.reference = Some(guess(m.as_str().trim().to_uppercase(), 0.8, format!("Follows “{}”.", label.as_str()), l));
        }
        if t.invoice.is_none()
            && let Some(c) = INVOICE.captures(&l.plain)
            && let Some(m) = c.get(2)
            && digits(m.as_str()) >= 3
            && parse::dates(m.as_str(), month_first).is_empty()
            && parse::amounts(m.as_str(), "").is_empty()
        {
            t.invoice = Some(guess(m.as_str().trim().to_uppercase(), 0.8, "The number of this invoice.", l));
        }
        if t.notice.is_none()
            && let Some((c, n)) = NOTICE.iter().find_map(|r| r.captures(&both).filter(|c| c.get(0).is_some_and(|m| here(m.start()))).and_then(|c| { let n = span(&c[1], &c[2])?; Some((c[0].to_string(), n)) }))
        {
            t.notice = Some(guess(n, 0.8, format!("From the words “{c}”."), l));
        }
        if t.renews.is_none()
            && let Some(w) = RENEWS.iter().find(|w| both.find(**w).is_some_and(here))
        {
            t.renews = Some(guess(w.to_string(), 0.85, format!("Says “{w}”."), l));
        }
    }
    // How long it runs, counted from its start.
    for (i, l) in ls.iter().enumerate() {
        let near = |j: usize| ls.get(j).filter(|n| n.page == l.page);
        let both = near(i + 1).map_or(l.plain.clone(), |n| format!("{} {}", l.plain, n.plain));
        let Some((said, long)) = LENGTH.iter().find_map(|r| r.captures(&both).filter(|c| c.get(0).is_some_and(|m| m.start() < l.plain.len())).and_then(|c| { let n = span(&c[1], &c[2])?; Some((c[0].to_string(), n)) })) else { continue };
        if long.months == 0 || said.contains("notice") || has(&l.plain, "warranty") || has(&l.plain, "guarantee") || has(&l.plain, "garantie") {
            continue;
        }
        let from = |l: &Line| parse::dates(&l.plain, month_first).into_iter().find(|d| STARTS.iter().any(|s| has(&l.plain[..d.start], s)));
        let Some(start) = from(l).or_else(|| ls.iter().filter(|x| x.page == l.page).find_map(from)) else { continue };
        if let Some(d) = parse_iso(&start.iso) {
            let end = format_iso(add_months(d, long.months));
            t.ends = Some(guess(end, 0.74, format!("Counted from {}: “{said}”.", start.iso), l));
            break;
        }
    }
    t
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::extract::lines;
    use crate::core::text::Word;

    fn go(s: &str) -> Terms {
        let w: Vec<Word> = s.lines().enumerate().flat_map(|(i, l)| l.split_whitespace().enumerate().map(move |(j, w)| Word { text: w.into(), x: 0.1 + j as f32 * 0.05, y: 0.05 + i as f32 * 0.03, w: 0.04, h: 0.012, conf: 96, line: i as u32 }).collect::<Vec<_>>()).collect();
        read(&lines(&[w]), false)
    }
    fn n(s: &str) -> Option<(i32, i64)> {
        go(s).notice.map(|g| (g.value.months, g.value.days))
    }

    #[test]
    fn numbers_of_customers_and_invoices() {
        let t = go("Customer number 4471 0932\nInvoice number: RL-2026-1187\nDate 14 March 2026");
        assert_eq!(bare(&t.reference.unwrap().value), "44710932");
        assert_eq!(t.invoice.unwrap().value, "RL-2026-1187");
        assert_eq!(bare(&go("Kundennummer: 99 120 44").reference.unwrap().value), "9912044");
        assert_eq!(go("Policy number HWM-55-203981").reference.unwrap().value, "HWM-55-203981");
        assert_eq!(go("Invoice 2026-0418").invoice.unwrap().value, "2026-0418");
        let t = go("Invoice date 5 October 2026\nInvoice total £254.04\nAccount statement\nYour customer service team");
        assert!(t.invoice.is_none() && t.reference.is_none(), "{t:?}");
    }

    #[test]
    fn notice_in_several_languages() {
        assert_eq!(n("You can cancel with 30 days' notice in writing."), Some((0, 30)));
        assert_eq!(n("Notice one month, in writing"), Some((1, 0)));
        assert_eq!(n("a notice period of six weeks applies"), Some((0, 42)));
        assert_eq!(n("Die Kündigungsfrist beträgt 3 Monate zum Vertragsende."), Some((3, 0)));
        assert_eq!(n("kündbar mit einer Frist von vier Wochen"), Some((0, 28)));
        assert_eq!(n("avec un préavis de deux mois"), Some((2, 0)));
        assert_eq!(n("con un preaviso de 15 días"), Some((0, 15)));
        assert_eq!(n("met een opzegtermijn van één maand"), Some((1, 0)));
        assert_eq!(n("Please give at least three\nmonths' notice before moving out"), Some((3, 0)));
        assert_eq!(n("We noticed two days of rain. Important notice: read this."), None);
    }

    #[test]
    fn the_end_is_counted_from_the_start() {
        let t = go("for the back room, from 1 September 2026 for twelve months.\nNotice one month, in writing");
        assert_eq!(t.ends.as_ref().unwrap().value, "2027-09-01");
        assert_eq!(t.notice.unwrap().value.before("2027-09-01").unwrap(), "2027-08-01");
        let t = go("Contract start 20 February 2025\nMinimum term 24 months\nAfter that the contract renews automatically for 12 months.");
        assert_eq!(t.ends.unwrap().value, "2027-02-20");
        assert!(t.renews.is_some());
        assert_eq!(go("Date 27 March 2025\nGuarantee for 2 years from 27 March 2025").ends, None);
        assert_eq!(go("Vertragsbeginn 01.04.2026\nLaufzeit 12 Monate").ends.unwrap().value, "2027-04-01");
    }

    #[test]
    fn giving_notice_at_the_end_of_a_short_month() {
        assert_eq!(Notice { months: 1, days: 0 }.before("2027-03-31").unwrap(), "2027-02-28");
        assert_eq!(Notice { months: 0, days: 30 }.before("2027-02-20").unwrap(), "2027-01-21");
    }
}
