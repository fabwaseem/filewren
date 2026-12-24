// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum
//! Reading a letter for its date, sender, kind and amount.
//!
//! Everything here is a guess and is treated as one: each value carries how sure it is, the reason,
//! the words it came from and where they stand on the page.
use super::parse::{self, Money};
use super::text::{Word, plain};
use serde::{Deserialize, Serialize};

pub const KINDS: &[&str] = &[
    "Bill", "Invoice", "Receipt", "Bank statement", "Contract", "Insurance policy", "Tax notice", "Payslip", "Medical letter", "Warranty", "Certificate", "Ticket or booking", "Notice", "Letter",
];

/// Nothing below this is worth showing.
const FLOOR: f32 = 0.25;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Guess<T> {
    pub value: T,
    /// 0 to 1.
    pub sure: f32,
    /// One plain sentence.
    pub why: String,
    pub quote: Option<String>,
    pub page: Option<u32>,
    /// x, y, width, height as fractions of the page.
    pub at: Option<[f32; 4]>,
    /// The rule behind it, if one was.
    #[serde(default)]
    pub rule: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ReminderGuess {
    pub kind: String,
    pub guess: Guess<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Facts {
    pub date: Option<Guess<String>>,
    pub sender: Option<Guess<String>>,
    pub kind: Option<Guess<String>>,
    pub amount: Option<Guess<Money>>,
    pub title: Option<Guess<String>>,
    pub drawer: Option<Guess<i64>>,
    pub tags: Vec<Guess<String>>,
    pub reminders: Vec<ReminderGuess>,
    /// The small print: numbers, notice, how long it runs.
    pub terms: super::terms::Terms,
    /// Filed by a rule, with nobody looking.
    pub by_itself: bool,
    /// Fields a person has checked. Everything else is still only a guess.
    pub checked: Vec<String>,
}

pub struct Context<'a> {
    pub month_first: bool,
    pub currency: &'a str,
    /// Today, so a due date is not taken for the date of the letter.
    pub today: &'a str,
    /// Senders already in the archive.
    pub known: &'a [String],
    /// The names of the people who receive the post. Never a sender.
    pub mine: &'a [String],
}

pub(super) struct Line {
    pub page: u32,
    pub raw: String,
    pub plain: String,
    pub at: [f32; 4],
    tall: f32,
    conf: f32,
}

pub(super) fn lines(pages: &[Vec<Word>]) -> Vec<Line> {
    let mut out = Vec::new();
    for (p, words) in pages.iter().enumerate() {
        for g in words.chunk_by(|a, b| a.line == b.line) {
            let raw = g.iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" ");
            let (mut x0, mut y0, mut x1, mut y1) = (1f32, 1f32, 0f32, 0f32);
            for w in g {
                x0 = x0.min(w.x);
                y0 = y0.min(w.y);
                x1 = x1.max(w.x + w.w);
                y1 = y1.max(w.y + w.h);
            }
            let mut hs: Vec<f32> = g.iter().map(|w| w.h).collect();
            hs.sort_by(f32::total_cmp);
            out.push(Line { page: p as u32, plain: plain(&raw), raw, at: [x0, y0, x1 - x0, y1 - y0], tall: hs[hs.len() / 2], conf: g.iter().map(|w| f32::from(w.conf)).sum::<f32>() / g.len() as f32 / 100.0 });
        }
    }
    out
}

/// Whole words only: "date" is not in "update".
pub(super) fn has(line: &str, phrase: &str) -> bool {
    find(line, phrase).is_some()
}

fn find(line: &str, phrase: &str) -> Option<usize> {
    let ok = |c: Option<char>| c.is_none_or(|c| !c.is_alphanumeric());
    line.match_indices(phrase).find(|(i, _)| ok(line[..*i].chars().next_back()) && ok(line[i + phrase.len()..].chars().next())).map(|m| m.0)
}

fn any<'a>(line: &str, list: &[&'a str]) -> Option<&'a str> {
    list.iter().copied().find(|p| has(line, p))
}

pub(super) fn guess<T>(value: T, sure: f32, why: impl Into<String>, l: &Line) -> Guess<T> {
    // Poorly read letters make for poor guesses.
    let sure = (sure * (0.55 + 0.45 * l.conf)).clamp(0.0, 0.97);
    Guess { value, sure, why: why.into(), quote: Some(l.raw.clone()), page: Some(l.page), at: Some(l.at), rule: None }
}

const ISSUED: &[&str] = &[
    "invoice date", "date of issue", "issue date", "bill date", "statement date", "date issued", "issued on", "issued", "letter date", "rechnungsdatum", "ausstellungsdatum", "datum", "date de facture", "date d'emission", "le", "emis le", "fecha de emision", "fecha", "data emissione", "data fattura", "data di emissione", "factuurdatum", "data de emissao", "data wystawienia", "data", "date", "dated",
];
const DUE: &[&str] = &[
    "payment due", "due date", "due by", "pay by", "please pay by", "to be paid by", "payable by", "due on", "due", "payment date", "zahlbar bis", "fallig am", "fallig", "falligkeitsdatum", "zahlungsziel", "a payer avant le", "date d'echeance", "echeance", "date limite de paiement", "fecha de vencimiento", "vencimiento", "vence", "pagar antes del", "scadenza", "da pagare entro", "vervaldatum", "te betalen voor", "uiterste betaaldatum", "data de vencimento", "vencimento", "termin platnosci", "termin zaplaty",
];
const EXPIRES: &[&str] = &["expires on", "expires", "expiry date", "expiry", "expiration date", "valid until", "valid to", "valid thru", "ends on", "cover ends", "gultig bis", "ablaufdatum", "lauft ab am", "valable jusqu'au", "date d'expiration", "expire le", "valido hasta", "caduca", "fecha de caducidad", "valido fino al", "scade il", "geldig tot", "verloopt op", "valido ate", "validade", "wazny do", "wazna do"];
const RENEWS: &[&str] = &["renewal date", "renews on", "renews", "renewal due", "due for renewal", "will renew", "renewal", "verlangert sich am", "verlangerung", "date de renouvellement", "renouvellement", "fecha de renovacion", "renovacion", "data di rinnovo", "rinnovo", "verlenging", "verlengd op", "renovacao", "data odnowienia"];
const NOT_A_LETTER_DATE: &[&str] = &["date of birth", "born", "birth", "dob", "geburtsdatum", "geboren", "ne le", "nee le", "nacimiento", "nascita", "nato il", "geboortedatum", "nascimento", "data urodzenia", "printed", "registered", "since", "last payment", "previous"];
const PERIOD: &[&str] = &["period", "from", "between", "zeitraum", "periode", "periodo", "vom", "du", "okres"];

fn date_guess(ls: &[Line], cx: &Context) -> (Option<Guess<String>>, Vec<ReminderGuess>) {
    let mut best: Option<(f32, Guess<String>)> = None;
    let mut rem: Vec<ReminderGuess> = Vec::new();
    let today = parse::parse_iso(cx.today);
    for (i, l) in ls.iter().enumerate() {
        let found = parse::dates(&l.plain, cx.month_first);
        for (k, d) in found.iter().enumerate() {
            let from = if k == 0 { 0 } else { found[k - 1].end };
            let mut label = l.plain[from..d.start].to_string();
            // In tables the label often stands right above the value.
            if label.trim().chars().filter(|c| c.is_alphabetic()).count() < 2
                && let Some(p) = ls[..i].iter().rev().take(3).find(|p| p.page == l.page && (p.at[0] - l.at[0]).abs() < 0.08 && l.at[1] - p.at[1] < 0.05 && parse::dates(&p.plain, cx.month_first).is_empty())
            {
                label = p.plain.clone();
            }
            let unclear = if d.ambiguous { " The day and month could be the other way round." } else { "" };
            let cut = if d.ambiguous { 0.18 } else { 0.0 };
            let mut remind = |kind: &str, word: &str, sure: f32| {
                let g = guess(d.iso.clone(), sure - cut, format!("Follows the words “{word}”.{unclear}"), l);
                if today.is_none_or(|t| parse::parse_iso(&d.iso).is_some_and(|x| x >= t)) && !rem.iter().any(|r| r.kind == kind && r.guess.value == g.value) {
                    rem.push(ReminderGuess { kind: kind.into(), guess: g });
                }
            };
            if let Some(w) = any(&label, RENEWS) {
                remind("renewal", w, 0.82);
                continue;
            }
            if let Some(w) = any(&label, EXPIRES) {
                remind("expiry", w, 0.85);
                continue;
            }
            if let Some(w) = any(&label, DUE) {
                remind("payment", w, 0.88);
                continue;
            }
            if any(&label, NOT_A_LETTER_DATE).is_some() {
                continue;
            }
            let issued = any(&label, ISSUED);
            let mut s: f32 = if issued.is_some_and(|w| w.len() > 8) { 0.92 } else if issued.is_some() { 0.82 } else { 0.5 };
            if l.page == 0 && l.at[1] < 0.4 {
                s += 0.12;
            }
            if l.page > 0 {
                s -= 0.2;
            }
            if issued.is_none() && any(&label, PERIOD).is_some() || found.len() > 1 && issued.is_none() {
                s -= 0.18;
            }
            if l.raw.chars().count() > 70 && issued.is_none() {
                s -= 0.12;
            }
            if let (Some(t), Some(x)) = (today, parse::parse_iso(&d.iso)) {
                if x > parse::add_days(t, 3) {
                    s -= 0.4;
                }
                if x < parse::add_months(t, -12 * 40) {
                    s -= 0.25;
                }
            }
            s -= cut;
            let why = match issued {
                Some(w) => format!("Follows the word{} “{w}”.{unclear}", if w.contains(' ') { "s" } else { "" }),
                None if l.page == 0 && l.at[1] < 0.4 => format!("The first date near the top of the letter.{unclear}"),
                None => format!("A date found on page {}.{unclear}", l.page + 1),
            };
            let g = guess(d.iso.clone(), s, why, l);
            if s > FLOOR && best.as_ref().is_none_or(|b| s > b.0 + 0.001) {
                best = Some((s, g));
            }
        }
    }
    (best.map(|b| b.1), rem)
}

const TOTAL: &[(&str, f32)] = &[
    ("total due", 0.95), ("amount due", 0.95), ("total amount due", 0.96), ("balance due", 0.92), ("total to pay", 0.95), ("amount to pay", 0.95), ("please pay", 0.9), ("grand total", 0.93), ("total payable", 0.95), ("total paid", 0.9), ("amount paid", 0.88), ("net pay", 0.93), ("closing balance", 0.85), ("annual premium", 0.86), ("total premium", 0.9), ("total cost", 0.85), ("total amount", 0.88),
    ("gesamtbetrag", 0.94), ("rechnungsbetrag", 0.94), ("zu zahlen", 0.93), ("zahlbetrag", 0.94), ("endbetrag", 0.93), ("gesamtsumme", 0.9), ("summe", 0.72), ("auszahlungsbetrag", 0.92),
    ("total ttc", 0.95), ("net a payer", 0.95), ("montant du", 0.93), ("montant total", 0.88), ("total a pagar", 0.95), ("importe total", 0.93), ("totale da pagare", 0.95), ("totale fattura", 0.92), ("importo totale", 0.92), ("totaal te betalen", 0.95), ("te betalen", 0.9), ("totaalbedrag", 0.92), ("valor total", 0.9), ("total da fatura", 0.92), ("do zaplaty", 0.95), ("razem", 0.8), ("kwota do zaplaty", 0.95),
    ("total", 0.8), ("totale", 0.78), ("totaal", 0.78), ("gesamt", 0.72), ("premium", 0.68), ("deposit", 0.45), ("rent", 0.5), ("price", 0.5),
];
const NOT_TOTAL: &[&str] = &["subtotal", "sub-total", "sub total", "zwischensumme", "vat", "mwst", "ust", "tva", "iva", "btw", "tax", "net total", "netto", "excl", "excluding", "ht", "previous", "last bill", "discount", "limit", "sum insured", "cover up to", "excess", "per month", "per kwh", "unit", "change", "cash", "tendered", "opening balance"];

fn amount_guess(ls: &[Line], cx: &Context) -> Option<Guess<Money>> {
    let mut best: Option<(f32, Guess<Money>)> = None;
    let all: Vec<(usize, parse::FoundMoney)> = ls.iter().enumerate().flat_map(|(i, l)| parse::amounts(&l.plain, cx.currency).into_iter().map(move |m| (i, m))).collect();
    let most = all.iter().map(|a| a.1.money.minor).max().unwrap_or(0);
    for (i, m) in &all {
        let l = &ls[*i];
        if m.money.minor <= 0 {
            continue;
        }
        let mut label = l.plain[..m.start].to_string();
        if label.trim().is_empty()
            && let Some(p) = ls.iter().filter(|p| p.page == l.page && !std::ptr::eq(*p, l) && (p.at[1] - l.at[1]).abs() < 0.012 && p.at[0] < l.at[0]).max_by(|a, b| a.at[0].total_cmp(&b.at[0])).or_else(|| ls[..*i].last().filter(|p| p.page == l.page && parse::amounts(&p.plain, cx.currency).is_empty()))
        {
            label = p.plain.clone();
        }
        let hit = TOTAL.iter().filter(|t| has(&label, t.0)).max_by(|a, b| a.1.total_cmp(&b.1));
        let mut s = hit.map_or(0.32, |h| h.1);
        if any(&label, NOT_TOTAL).is_some() {
            s -= 0.4;
        }
        if m.money.minor == most {
            s += 0.04;
        }
        if !m.marked {
            s -= 0.1;
        }
        let why = match hit {
            Some(h) => format!("Follows “{}”.{}", h.0, if m.marked { "" } else { " The currency is your usual one; none was printed." }),
            None if m.money.minor == most => "The largest amount in the document.".to_string(),
            None => "An amount without a clear label.".to_string(),
        };
        if s > FLOOR && best.as_ref().is_none_or(|b| s > b.0 || (s == b.0 && m.money.minor > b.1.value.minor)) {
            best = Some((s, guess(m.money.clone(), s, why, l)));
        }
    }
    best.map(|b| b.1)
}

/// Words that point to a kind, with their weight. A heading counts double.
const SIGNS: &[(&str, &[(&str, f32)])] = &[
    ("Bill", &[("your bill", 3.0), ("electricity bill", 4.0), ("gas bill", 4.0), ("water bill", 4.0), ("energy bill", 4.0), ("phone bill", 4.0), ("broadband", 1.5), ("kwh", 2.0), ("meter reading", 2.5), ("standing charge", 2.5), ("tariff", 1.5), ("stromrechnung", 4.0), ("zahlerstand", 2.5), ("facture d'electricite", 4.0), ("factura de luz", 4.0), ("bolletta", 4.0), ("energierekening", 4.0), ("council tax bill", 3.0)]),
    ("Invoice", &[("invoice", 2.5), ("tax invoice", 3.0), ("invoice number", 3.0), ("invoice no", 3.0), ("rechnung", 2.5), ("rechnungsnummer", 3.0), ("facture", 2.5), ("factura", 2.5), ("fattura", 2.5), ("factuur", 2.5), ("fatura", 2.5), ("faktura", 2.5)]),
    ("Receipt", &[("receipt", 3.0), ("thank you for your purchase", 3.0), ("change due", 2.0), ("cash", 0.8), ("till", 1.0), ("card payment", 1.2), ("quittung", 3.0), ("kassenbon", 3.5), ("ticket de caisse", 3.5), ("recu", 1.5), ("recibo", 3.0), ("ricevuta", 3.0), ("scontrino", 3.5), ("kassabon", 3.5), ("paragon", 3.0), ("items", 0.5), ("card ending", 2.0), ("visa", 1.0), ("mastercard", 1.0), ("cashier", 1.5), ("kartenzahlung", 2.0)]),
    ("Bank statement", &[("bank statement", 4.0), ("statement of account", 3.5), ("opening balance", 2.5), ("closing balance", 2.5), ("sort code", 1.0), ("account summary", 2.0), ("kontoauszug", 4.0), ("releve de compte", 4.0), ("extracto bancario", 4.0), ("estratto conto", 4.0), ("rekeningafschrift", 4.0), ("wyciag bankowy", 4.0)]),
    ("Contract", &[("agreement", 1.5), ("tenancy agreement", 4.0), ("contract", 2.0), ("terms and conditions", 0.8), ("hereby agree", 2.0), ("the parties", 2.0), ("signed by", 1.0), ("landlord", 1.0), ("vertrag", 2.5), ("mietvertrag", 4.0), ("contrat", 2.5), ("contrato", 2.5), ("contratto", 2.5), ("overeenkomst", 2.5), ("umowa", 2.5)]),
    ("Insurance policy", &[("policy number", 2.5), ("policy schedule", 3.5), ("certificate of insurance", 3.5), ("insurance", 1.5), ("premium", 1.5), ("sum insured", 2.5), ("policyholder", 2.5), ("cover", 0.8), ("excess", 0.8), ("versicherungsschein", 4.0), ("versicherung", 2.0), ("police d'assurance", 4.0), ("assurance", 2.0), ("poliza", 3.0), ("polizza", 3.0), ("polis", 2.5), ("polisa", 3.0)]),
    ("Tax notice", &[("tax calculation", 3.5), ("tax return", 2.5), ("self assessment", 3.0), ("tax year", 2.0), ("tax office", 2.0), ("notice of assessment", 3.5), ("council tax", 2.5), ("steuerbescheid", 4.0), ("finanzamt", 3.0), ("avis d'imposition", 4.0), ("impots", 2.0), ("agencia tributaria", 3.0), ("agenzia delle entrate", 3.0), ("belastingdienst", 3.0), ("urzad skarbowy", 3.0)]),
    ("Payslip", &[("payslip", 4.0), ("pay slip", 4.0), ("net pay", 3.0), ("gross pay", 3.0), ("national insurance", 1.0), ("gehaltsabrechnung", 4.0), ("lohnabrechnung", 4.0), ("bulletin de paie", 4.0), ("nomina", 3.0), ("busta paga", 4.0), ("loonstrook", 4.0)]),
    ("Medical letter", &[("appointment", 1.2), ("clinic", 1.5), ("hospital", 1.8), ("patient", 2.0), ("consultant", 1.0), ("dental", 1.8), ("prescription", 2.0), ("vaccination", 2.0), ("diagnosis", 2.0), ("praxis", 1.5), ("krankenhaus", 2.0), ("ordonnance", 2.0), ("hopital", 2.0)]),
    ("Warranty", &[("warranty", 3.0), ("guarantee", 2.0), ("warranty card", 4.0), ("serial number", 1.5), ("garantie", 2.5), ("garantieschein", 4.0), ("garantia", 2.5), ("garanzia", 2.5), ("gwarancja", 2.5)]),
    ("Certificate", &[("certificate", 2.0), ("this is to certify", 4.0), ("certify that", 3.0), ("bescheinigung", 2.5), ("urkunde", 3.0), ("attestation", 2.5), ("certificado", 2.5), ("certificato", 2.5), ("zaswiadczenie", 3.0)]),
    ("Ticket or booking", &[("booking reference", 3.5), ("booking confirmation", 3.5), ("e-ticket", 3.5), ("itinerary", 2.5), ("departure", 1.5), ("check-in", 1.5), ("seat", 0.8), ("reservation", 1.5), ("buchungsbestatigung", 3.5)]),
    ("Notice", &[("notice", 1.0), ("reminder", 1.5), ("we are writing to inform", 2.0), ("changes to", 1.2), ("school", 0.8), ("mahnung", 3.0), ("final notice", 2.5), ("important information", 1.5)]),
    ("Letter", &[("dear", 1.6), ("yours sincerely", 2.0), ("yours faithfully", 2.0), ("kind regards", 1.4), ("sehr geehrte", 2.0), ("mit freundlichen grussen", 2.0), ("madame, monsieur", 1.6), ("estimado", 1.6), ("gentile", 1.4), ("geachte", 1.6)]),
];

/// The clearest sign of a kind: its line, its word and how much it weighs.
type Sign<'a> = (&'a Line, &'a str, f32);

fn kind_guess(ls: &[Line]) -> Option<Guess<String>> {
    let mut hs: Vec<f32> = ls.iter().map(|l| l.tall).collect();
    hs.sort_by(f32::total_cmp);
    let usual = hs.get(hs.len() / 2).copied().unwrap_or(0.012);
    let mut scores: Vec<(&str, f32, Option<Sign>)> = Vec::new();
    for (kind, signs) in SIGNS {
        let mut total = 0.0;
        let mut top: Option<Sign> = None;
        for (w, weight) in *signs {
            // Each sign counts once, where it stands best.
            let Some((l, v)) = ls.iter().filter(|l| has(&l.plain, w)).map(|l| (l, if l.page == 0 && l.at[1] < 0.35 && (l.tall > usual * 1.25 || l.raw.len() < 32) { weight * 2.0 } else if l.page == 0 { *weight } else { weight * 0.5 })).max_by(|a, b| a.1.total_cmp(&b.1)) else { continue };
            total += v;
            if top.is_none_or(|t| v > t.2) {
                top = Some((l, w, v));
            }
        }
        scores.push((kind, total, top));
    }
    scores.sort_by(|a, b| b.1.total_cmp(&a.1));
    let (kind, s, Some((l, w, _))) = scores[0] else { return None };
    let second = scores[1].1;
    let sure = (0.3 + 0.62 * (s / (s + 3.0)) + 0.18 * ((s - second) / s) - 0.1).min(0.95);
    (s >= 1.4).then(|| guess(kind.to_string(), sure, if second > s * 0.7 { format!("Contains “{w}”. It could also be a {}.", scores[1].0.to_lowercase()) } else { format!("Contains “{w}”.") }, l))
}

const FIRM: &[&str] = &["ltd", "limited", "plc", "llp", "llc", "inc", "corp", "gmbh", "ag", "kg", "ug", "e.v", "sarl", "sas", "s.a", "sa", "s.l", "sl", "s.r.l", "srl", "s.p.a", "spa", "b.v", "bv", "n.v", "nv", "sp. z o.o", "lda", "council", "bank", "insurance", "energy", "university", "school", "hospital", "clinic", "surgery", "practice", "society", "association", "trust", "ministry", "department", "stadtwerke", "finanzamt", "versicherung", "mairie", "ayuntamiento", "comune", "gemeente"];
const NOT_SENDER: &[&str] = &["invoice", "receipt", "statement", "bill", "date", "page", "dear", "to:", "attention", "ref", "reference", "policy", "schedule", "agreement", "contract", "certificate", "notice", "rechnung", "facture", "factura", "fattura", "factuur", "faktura", "total", "tel", "phone", "telephone", "account", "customer", "number", "private and confidential", "welcome", "thank you", "warranty", "payslip", "letter", "your", "re:", "subject"];

fn domain(plain_line: &str) -> Option<(String, String)> {
    for t in plain_line.split(|c: char| c.is_whitespace() || matches!(c, ',' | ';' | '(' | ')' | '|' | '<' | '>')) {
        let t = t.trim_matches(|c: char| !c.is_alphanumeric());
        let host = t.rsplit('@').next().unwrap_or(t).trim_start_matches("https://").trim_start_matches("http://").split('/').next().unwrap_or("").trim_start_matches("www.");
        let parts: Vec<&str> = host.split('.').collect();
        if parts.len() < 2 || parts.iter().any(|p| p.is_empty() || !p.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')) || parts[parts.len() - 1].len() < 2 || parts[parts.len() - 1].chars().any(|c| c.is_ascii_digit()) {
            continue;
        }
        let web = t.contains('@') || t.contains("www.") || t.starts_with("http") || matches!(parts[parts.len() - 1], "com" | "org" | "net" | "uk" | "de" | "fr" | "es" | "it" | "nl" | "pt" | "pl" | "eu" | "example" | "test" | "gov" | "edu" | "ie" | "ch" | "at" | "be" | "ca" | "au");
        let own = if parts.len() > 2 && matches!(parts[parts.len() - 2], "co" | "com" | "org" | "gov" | "ac" | "net") { parts[parts.len() - 3] } else { parts[parts.len() - 2] };
        if web && own.len() > 2 && !matches!(own, "gmail" | "outlook" | "hotmail" | "yahoo" | "icloud" | "gmx" | "web") {
            return Some((host.to_string(), own.to_string()));
        }
    }
    None
}

/// The web address a letter names, the steadiest mark of who sent it.
pub fn web_mark(pages: &[Vec<Word>]) -> Option<String> {
    lines(pages).iter().find_map(|l| domain(&l.plain)).map(|d| d.0)
}

fn squash(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).collect()
}

/// "NORTHMOOR ENERGY LTD" reads better as "Northmoor Energy Ltd". Mixed case is left alone.
fn tidy_name(s: &str) -> String {
    let t = s.trim().trim_matches(|c: char| !c.is_alphanumeric() && c != '.' && c != '&' && c != ')').trim();
    let letters: Vec<char> = t.chars().filter(|c| c.is_alphabetic()).collect();
    if letters.len() > 4 && letters.iter().all(|c| c.is_uppercase()) {
        t.split(' ')
            .map(|w| {
                if w.chars().count() <= 3 && !matches!(plain(w).as_str(), "ltd" | "and" | "the" | "inc" | "of" | "for" | "co") {
                    return w.to_string();
                }
                let mut c = w.chars();
                c.next().map(|f| f.to_uppercase().collect::<String>() + &c.as_str().to_lowercase()).unwrap_or_default()
            })
            .collect::<Vec<_>>()
            .join(" ")
    } else {
        t.to_string()
    }
}

fn sender_guess(ls: &[Line], cx: &Context) -> Option<Guess<String>> {
    // Someone already in the archive is the best guess there is.
    let mut known: Option<(f32, Guess<String>)> = None;
    for k in cx.known {
        let p = plain(k);
        if p.chars().count() < 4 {
            continue;
        }
        if let Some(l) = ls.iter().find(|l| has(&l.plain, &p)) {
            let s = if l.page == 0 && l.at[1] < 0.3 { 0.93 } else if l.page == 0 { 0.74 } else { 0.55 } + p.len().min(30) as f32 * 0.0005;
            if known.as_ref().is_none_or(|b| s > b.0) {
                known = Some((s, guess(k.clone(), s, "This name is already in your archive.", l)));
            }
        }
    }
    let mut best: Option<(f32, Guess<String>)> = None;
    let mine: Vec<String> = cx.mine.iter().map(|m| plain(m)).filter(|m| !m.is_empty()).collect();
    let web = ls.iter().find_map(|l| domain(&l.plain));
    let tallest = ls.iter().filter(|l| l.page == 0 && l.at[1] < 0.25).map(|l| l.tall).fold(0.0, f32::max);
    for (i, l) in ls.iter().enumerate().filter(|(_, l)| l.page == 0) {
        let n = l.raw.chars().count();
        let letters = l.raw.chars().filter(|c| c.is_alphabetic()).count();
        if !(3..=60).contains(&n) || letters * 10 < n * 6 || any(&l.plain, NOT_SENDER).is_some() || mine.iter().any(|m| has(&l.plain, m)) || l.plain.contains('@') || l.plain.contains("www.") {
            continue;
        }
        let near = l.at[1] < 0.22;
        let mut s: f32 = 0.0;
        let mut why = String::new();
        if near && tallest > 0.0 && l.tall >= tallest * 0.92 && l.tall > 0.0 {
            s = 0.5;
            why = "The largest line at the top of the page.".into();
        }
        if let Some(w) = any(&l.plain, FIRM)
            && n < 48
        {
            let v = if near { 0.7 } else if l.at[1] > 0.85 { 0.58 } else { 0.34 };
            if v > s {
                s = v;
                why = format!("Looks like the name of an organisation (“{w}”).");
            } else {
                s += 0.18;
            }
        }
        if let Some((host, own)) = &web {
            let (a, b) = (squash(&l.plain), squash(own));
            if b.len() > 3 && (a.contains(&b) || (a.len() > 4 && b.contains(&a))) {
                s = s.max(0.6) + 0.22;
                why = format!("Matches the web address {host}.");
            }
        }
        if i < 3 && s > 0.0 {
            s += 0.05;
        }
        // "Insurance since 1911" is a slogan under the name, not the name.
        if ["since", "established", "seit", "depuis", "desde", "dal", "sinds"].iter().any(|w| has(&l.plain, w)) && l.plain.bytes().any(|b| b.is_ascii_digit()) {
            s -= 0.4;
        }
        if s > FLOOR && best.as_ref().is_none_or(|b| s > b.0) {
            best = Some((s, guess(tidy_name(&l.raw), s, why, l)));
        }
    }
    match (known, best) {
        (Some(k), Some(b)) => Some(if k.0 + 0.05 >= b.0 { k.1 } else { b.1 }),
        (k, b) => k.or(b).map(|x| x.1),
    }
}

const TAGS: &[(&str, &[&str])] = &[
    ("energy", &["electricity", "kwh", "gas supply", "strom", "electricite"]),
    ("water", &["water services", "water bill", "wastewater", "wasserversorgung"]),
    ("internet", &["broadband", "fibre", "internet"]),
    ("home", &["tenancy", "mortgage", "landlord", "boiler", "home insurance", "buildings insurance"]),
    ("car", &["vehicle", "mot", "motor insurance", "registration plate", "fahrzeug", "kfz"]),
    ("health", &["patient", "clinic", "dental", "hospital", "prescription", "optician"]),
    ("school", &["school", "pupil", "term dates", "schule"]),
    ("tax", &["self assessment", "tax year", "steuerbescheid", "tax return", "council tax", "donation", "gift aid"]),
    ("travel", &["booking reference", "itinerary", "departure", "hotel"]),
    ("work", &["payslip", "net pay", "employer", "gehaltsabrechnung"]),
];

fn tag_guesses(ls: &[Line]) -> Vec<Guess<String>> {
    let mut out: Vec<Guess<String>> = Vec::new();
    for (tag, words) in TAGS {
        let hits: Vec<(&Line, &str)> = words.iter().filter_map(|w| ls.iter().find(|l| has(&l.plain, w)).map(|l| (l, *w))).collect();
        if let Some((l, w)) = hits.first() {
            out.push(guess(tag.to_string(), 0.42 + 0.16 * hits.len().min(3) as f32, format!("Mentions “{w}”."), l));
        }
    }
    out.sort_by(|a, b| b.sure.total_cmp(&a.sure));
    out.truncate(3);
    out
}

const SUBJECT: &[&str] = &["re:", "subject:", "betreff:", "objet :", "objet:", "asunto:", "oggetto:", "betreft:", "assunto:", "dotyczy:"];

fn title_guess(ls: &[Line]) -> Option<Guess<String>> {
    ls.iter().filter(|l| l.page == 0).find_map(|l| {
        let s = SUBJECT.iter().find(|s| l.plain.starts_with(**s))?;
        let rest: String = l.raw.chars().skip(s.chars().count()).collect::<String>().trim().chars().take(70).collect();
        (rest.chars().count() > 3).then(|| guess(rest, 0.85, "The subject line of the letter.", l))
    })
}

fn warranty(ls: &[Line], bought: Option<&Guess<String>>) -> Option<ReminderGuess> {
    static YEARS: std::sync::LazyLock<Option<regex::Regex>> = std::sync::LazyLock::new(|| regex::Regex::new(r"\b(\d{1,2}|one|two|three|five|ten)[ -](year|years|month|months|jahre|jahr|ans|anos|anni|jaar)\b.{0,24}\b(warranty|guarantee|garantie|garantia|garanzia)|\b(warranty|guarantee|garantie|garantia|garanzia)\b.{0,24}?\b(\d{1,2}|one|two|three|five|ten)[ -](year|years|month|months|jahre|jahr|ans|anos|anni|jaar)\b").ok());
    let b = bought?;
    let start = parse::parse_iso(&b.value)?;
    ls.iter().find_map(|l| {
        let c = YEARS.as_ref()?.captures(&l.plain)?;
        let (n, unit) = (c.get(1).or(c.get(5))?.as_str(), c.get(2).or(c.get(6))?.as_str());
        let n: i32 = match n { "one" => 1, "two" => 2, "three" => 3, "five" => 5, "ten" => 10, n => n.parse().ok()? };
        let months = if unit.starts_with("month") { n } else { n * 12 };
        if !(1..=360).contains(&months) {
            return None;
        }
        let end = parse::format_iso(parse::add_months(start, months));
        Some(ReminderGuess { kind: "warranty".into(), guess: guess(end, b.sure * 0.8, format!("Counted from {} for {n} {unit}.", b.value), l) })
    })
}

pub fn terms(pages: &[Vec<Word>], month_first: bool) -> super::terms::Terms {
    super::terms::read(&lines(pages), month_first)
}

pub fn read(pages: &[Vec<Word>], cx: &Context) -> Facts {
    let ls = lines(pages);
    if ls.is_empty() {
        return Facts::default();
    }
    let (date, mut reminders) = date_guess(&ls, cx);
    let kind = kind_guess(&ls);
    if let Some(w) = warranty(&ls, date.as_ref())
        && w.guess.value.as_str() >= cx.today
    {
        reminders.push(w);
    }
    reminders.sort_by(|a, b| b.guess.sure.total_cmp(&a.guess.sure));
    reminders.truncate(3);
    Facts { sender: sender_guess(&ls, cx), amount: amount_guess(&ls, cx), title: title_guess(&ls), tags: tag_guesses(&ls), terms: super::terms::read(&ls, cx.month_first), date, kind, reminders, ..Default::default() }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Lines as `size|text`, spread down one page. Size 1 is ordinary print.
    fn page(s: &str) -> Vec<Word> {
        let ls: Vec<&str> = s.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
        let step = 0.9 / ls.len().max(12) as f32;
        ls.iter()
            .enumerate()
            .flat_map(|(i, l)| {
                let (size, t) = l.split_once('|').unwrap_or(("1", l));
                let k: f32 = size.parse().unwrap();
                t.split_whitespace().enumerate().map(move |(j, w)| Word { text: w.into(), x: 0.08 + j as f32 * 0.07, y: 0.04 + i as f32 * step, w: 0.06, h: 0.012 * k, conf: 95, line: i as u32 }).collect::<Vec<_>>()
            })
            .collect()
    }
    fn cx<'a>(known: &'a [String], mine: &'a [String]) -> Context<'a> {
        Context { month_first: false, currency: "GBP", today: "2026-04-01", known, mine }
    }
    fn go(s: &str) -> Facts {
        read(&[page(s)], &cx(&[], &["Marta Quill".into()]))
    }

    #[test]
    fn an_energy_bill() {
        let f = go("2|Northmoor Energy\nwww.northmoor-energy.example\nMarta Quill\n12 Alder Court\nBill date: 14 March 2026\nYour electricity bill\nPeriod 1 December 2025 to 28 February 2026\nUsage 512 kWh\nSubtotal £80.19\nVAT 5% £4.01\nTotal due £84.20\nPlease pay by 11 April 2026");
        assert_eq!(f.sender.as_ref().unwrap().value, "Northmoor Energy");
        assert_eq!(f.date.as_ref().unwrap().value, "2026-03-14");
        assert_eq!(f.kind.as_ref().unwrap().value, "Bill");
        assert_eq!(f.amount.as_ref().unwrap().value, Money { minor: 8420, currency: "GBP".into() });
        assert_eq!((f.reminders[0].kind.as_str(), f.reminders[0].guess.value.as_str()), ("payment", "2026-04-11"));
        assert_eq!(f.tags[0].value, "energy");
        assert!(f.amount.as_ref().unwrap().at.is_some() && f.date.unwrap().sure > 0.8);
    }

    #[test]
    fn a_german_invoice() {
        let f = go("1.8|Tischlerei Holm GmbH\nRechnung\nRechnungsdatum 03.02.2026\nNetto 1.050,00 €\nMwSt 19% 199,50 €\nGesamtbetrag 1.249,50 €\nZahlbar bis 17.04.2026");
        assert_eq!(f.sender.unwrap().value, "Tischlerei Holm GmbH");
        assert_eq!(f.date.unwrap().value, "2026-02-03");
        assert_eq!(f.kind.unwrap().value, "Invoice");
        assert_eq!(f.amount.unwrap().value, Money { minor: 124950, currency: "EUR".into() });
        assert_eq!(f.reminders[0].guess.value, "2026-04-17");
    }

    #[test]
    fn insurance_with_renewal_and_a_birthday() {
        let f = go("2|HARBOUR MUTUAL INSURANCE\nPolicy schedule\nDate of issue 2 January 2026\nDate of birth 4 May 1981\nAnnual premium £312.40\nSum insured £250,000.00\nRenewal date 1 February 2027");
        assert_eq!(f.sender.unwrap().value, "Harbour Mutual Insurance");
        assert_eq!(f.date.unwrap().value, "2026-01-02");
        assert_eq!(f.kind.unwrap().value, "Insurance policy");
        assert_eq!(f.amount.unwrap().value.minor, 31240);
        assert_eq!(f.reminders[0].kind, "renewal");
        assert_eq!(f.reminders[0].guess.value, "2027-02-01");
    }

    #[test]
    fn a_warranty_is_counted_from_the_purchase() {
        let f = go("2|Kettle & Co Ltd\nReceipt\nDate 10/03/2026\nToaster TK2 £49.00\nTotal £49.00\n2 year warranty included");
        let w = f.reminders.iter().find(|r| r.kind == "warranty").unwrap();
        assert_eq!(w.guess.value, "2028-03-10");
        let d = f.date.unwrap();
        assert!(d.why.contains("other way round") && d.sure < 0.85);
    }

    #[test]
    fn known_senders_win_and_recipients_never_do() {
        let known = ["Dr Imke Vos".to_string()];
        let mine = ["Marta Quill".to_string()];
        let f = read(&[page("2|Marta Quill\nSomething else\nDr. Imke Vos\nDear Marta")], &cx(&["Imke Vos".into()], &mine));
        assert_eq!(f.sender.unwrap().value, "Imke Vos");
        let f = read(&[page("2|Marta Quill\nplain words here")], &cx(&known, &mine));
        assert!(f.sender.is_none_or(|s| s.value != "Marta Quill"));
    }

    #[test]
    fn nothing_is_claimed_without_grounds() {
        let f = go("hello there\nsome words without meaning");
        assert!(f.date.is_none() && f.amount.is_none() && f.kind.is_none() && f.reminders.is_empty());
        assert_eq!(read(&[vec![]], &cx(&[], &[])), Facts::default());
    }

    #[test]
    fn bad_reading_lowers_confidence() {
        let mut p = page("Invoice date: 14 March 2026");
        let a = read(&[p.clone()], &cx(&[], &[])).date.unwrap().sure;
        p.iter_mut().for_each(|w| w.conf = 30);
        assert!(read(&[p], &cx(&[], &[])).date.unwrap().sure < a - 0.2);
    }

    #[test]
    fn web_addresses() {
        assert_eq!(domain("write to help@post.northmoor-energy.co.uk today").unwrap().1, "northmoor-energy");
        assert_eq!(domain("www.vos-clinic.example").unwrap().0, "vos-clinic.example");
        assert!(domain("version 1.2.3 and e.g. this").is_none());
        assert!(domain("marta@gmail.com").is_none());
    }
}
