// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum
//! The search box: plain words, "exact phrases", -not and a few fields such as from:northmoor.
use super::parse;
use super::text::tokens;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Query {
    /// Each term is one or more tokens that must stand next to each other.
    pub terms: Vec<Vec<String>>,
    pub not: Vec<Vec<String>>,
    pub from: Vec<String>,
    pub kind: Vec<String>,
    pub tag: Vec<String>,
    pub drawer: Vec<String>,
    pub after: Option<String>,
    pub before: Option<String>,
    pub min: Option<i64>,
    pub max: Option<i64>,
    pub is: Vec<String>,
    /// Words that look like a field but are not understood, to tell the person.
    pub unknown: Vec<String>,
}

/// Split at blanks, keeping "quoted parts" whole, also after a colon.
fn pieces(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quoted = false;
    for c in s.chars() {
        match c {
            '"' | '“' | '”' | '„' => {
                quoted = !quoted;
                cur.push('"');
            }
            c if c.is_whitespace() && !quoted => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            }
            c => cur.push(c),
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// 2026, 2026-03 or 2026-03-14 as first and last day.
fn span(v: &str) -> Option<(String, String)> {
    let p: Vec<&str> = v.split('-').collect();
    let first = match p.len() {
        1 => format!("{v}-01-01"),
        2 => format!("{v}-01"),
        _ => v.to_string(),
    };
    let a = parse::parse_iso(&first)?;
    let next = match p.len() {
        1 => parse::add_months(a, 12),
        2 => parse::add_months(a, 1),
        _ => parse::add_days(a, 1),
    };
    Some((parse::format_iso(a), parse::format_iso(parse::add_days(next, -1))))
}

fn money(v: &str) -> Option<i64> {
    let v: String = v.chars().filter(|c| c.is_ascii_digit() || matches!(c, '.' | ',')).collect();
    if v.is_empty() { None } else { parse::number(&v) }
}

pub fn parse_query(s: &str) -> Query {
    let mut q = Query::default();
    for p in pieces(s) {
        let (neg, body) = match p.strip_prefix('-') {
            Some(b) if !b.is_empty() => (true, b.to_string()),
            _ => (false, p),
        };
        let bare = body.replace('"', "");
        if let Some((k, v)) = bare.split_once(':').filter(|(k, v)| !neg && !v.is_empty() && !k.is_empty() && !body.starts_with('"')) {
            let val = v.trim().to_string();
            let known = match k.to_lowercase().as_str() {
                "from" | "sender" => { q.from.push(val); true }
                "type" | "kind" => { q.kind.push(val); true }
                "tag" => { q.tag.push(val); true }
                "drawer" | "in" => { q.drawer.push(val); true }
                "is" | "has" => { q.is.push(val.to_lowercase()); true }
                "year" | "date" => span(&val).map(|(a, b)| { q.after = Some(a); q.before = Some(b); }).is_some(),
                "after" | "since" => span(&val).map(|(a, _)| q.after = Some(a)).is_some(),
                "before" | "until" => span(&val).map(|(a, b)| q.before = Some(if k.eq_ignore_ascii_case("until") { b } else { parse::parse_iso(&a).map(|d| parse::format_iso(parse::add_days(d, -1))).unwrap_or(a) })).is_some(),
                "over" => money(&val).map(|m| q.min = Some(m)).is_some(),
                "under" => money(&val).map(|m| q.max = Some(m)).is_some(),
                "amount" => money(&val).map(|m| { q.min = Some(m); q.max = Some(m); }).is_some(),
                _ => false,
            };
            if known {
                continue;
            }
            if ["from", "type", "kind", "tag", "drawer", "in", "is", "has", "year", "date", "after", "before", "over", "under", "amount", "since", "until", "sender"].contains(&k.to_lowercase().as_str()) {
                q.unknown.push(bare);
                continue;
            }
        }
        let t = tokens(&bare);
        if t.is_empty() {
            continue;
        }
        if neg { q.not.push(t) } else { q.terms.push(t) }
    }
    q
}

/// One term for the search index. The last token also matches longer words.
pub fn fts(term: &[String]) -> String {
    // Tokens hold letters and digits only, so quoting them is enough.
    format!("\"{}\"*", term.join(" "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_phrases_and_fields() {
        let q = parse_query(r#"boiler "annual service" -draft from:"Northmoor Energy" type:bill tag:tax over:50 under:1,200.50 is:unchecked"#);
        assert_eq!(q.terms, [vec!["boiler".to_string()], vec!["annual".into(), "service".into()]]);
        assert_eq!(q.not, [vec!["draft".to_string()]]);
        assert_eq!(q.from, ["Northmoor Energy"]);
        assert_eq!((q.min, q.max), (Some(5000), Some(120050)));
        assert_eq!(q.is, ["unchecked"]);
        assert!(q.unknown.is_empty());
    }

    #[test]
    fn dates_cover_whole_months_and_years() {
        let q = parse_query("date:2024-02");
        assert_eq!((q.after.unwrap(), q.before.unwrap()), ("2024-02-01".into(), "2024-02-29".into()));
        let q = parse_query("after:2025 before:2026");
        assert_eq!((q.after.unwrap(), q.before.unwrap()), ("2025-01-01".into(), "2025-12-31".into()));
        assert_eq!(parse_query("year:soon").unknown, ["year:soon"]);
    }

    #[test]
    fn odd_input_is_harmless() {
        for s in ["", "   ", "\"", "-", ":", "from:", "\" OR 1=1 --", "a:b", "***", "((("] {
            let q = parse_query(s);
            for t in &q.terms {
                assert!(fts(t).chars().filter(|c| *c == '"').count() == 2);
            }
        }
        assert_eq!(parse_query("12:30").terms, [vec!["12".to_string(), "30".into()]]);
    }
}
