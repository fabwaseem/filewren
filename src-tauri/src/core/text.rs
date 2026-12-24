// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum
//! Page text, word boxes and the plain form that searching and guessing compare.
use serde::{Deserialize, Serialize};

/// A word and where it stands on the page as shown. Fractions of the page, from the top left.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Word {
    pub text: String,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    /// How sure the reader was, 0 to 100. Text that was already in a PDF counts as 100.
    pub conf: u8,
    /// Words on one line share a number.
    pub line: u32,
}

/// Lower case without accents, one output letter group per input letter.
pub fn plain(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars().flat_map(char::to_lowercase) {
        push_plain(&mut o, c);
    }
    o
}

fn push_plain(o: &mut String, c: char) {
    match c {
        'à'..='å' | 'ā' | 'ă' | 'ą' => o.push('a'),
        'æ' => o.push_str("ae"),
        'ç' | 'ć' | 'č' | 'ĉ' | 'ċ' => o.push('c'),
        'ď' | 'đ' | 'ð' => o.push('d'),
        'è'..='ë' | 'ē' | 'ė' | 'ę' | 'ě' => o.push('e'),
        'ğ' | 'ģ' => o.push('g'),
        'ì'..='ï' | 'ī' | 'į' | 'ı' => o.push('i'),
        'ķ' => o.push('k'),
        'ł' | 'ļ' | 'ľ' | 'ĺ' => o.push('l'),
        'ñ' | 'ń' | 'ņ' | 'ň' => o.push('n'),
        'ò'..='ö' | 'ø' | 'ō' | 'ő' => o.push('o'),
        'œ' => o.push_str("oe"),
        'ř' | 'ŕ' => o.push('r'),
        'ß' => o.push_str("ss"),
        'ś' | 'š' | 'ş' | 'ș' => o.push('s'),
        'ť' | 'ţ' | 'ț' => o.push('t'),
        'ù'..='ü' | 'ū' | 'ů' | 'ű' | 'ų' => o.push('u'),
        'ý' | 'ÿ' => o.push('y'),
        'ź' | 'ż' | 'ž' => o.push('z'),
        '\u{300}'..='\u{36f}' => {}
        '’' | '‘' | '`' | '´' => o.push('\''),
        '–' | '—' | '‐' | '‑' | '−' => o.push('-'),
        '\u{a0}' | '\u{202f}' | '\u{2009}' => o.push(' '),
        c => o.push(c),
    }
}

/// Split into the pieces the search index sees: letters and digits.
pub fn tokens(s: &str) -> Vec<String> {
    plain(s).split(|c: char| !c.is_alphanumeric()).filter(|t| !t.is_empty()).map(String::from).collect()
}

/// Words joined the way they are stored: spaces within a line, a new line between lines.
pub fn join(words: &[Word]) -> String {
    let mut o = String::new();
    let mut last = None;
    for w in words {
        if let Some(l) = last {
            o.push(if l == w.line { ' ' } else { '\n' });
        }
        // A blank inside a word would shift every box after it.
        o.extend(w.text.chars().map(|c| if c.is_whitespace() { '\u{b7}' } else { c }));
        last = Some(w.line);
    }
    o
}

/// Nine bytes a word: four 16-bit fractions and the confidence.
pub fn pack(words: &[Word]) -> Vec<u8> {
    let mut v = Vec::with_capacity(words.len() * 9);
    for w in words {
        for f in [w.x, w.y, w.w, w.h] {
            v.extend(((f.clamp(0.0, 1.0) * 65535.0).round() as u16).to_le_bytes());
        }
        v.push(w.conf);
    }
    v
}

pub fn unpack(text: &str, boxes: &[u8]) -> Vec<Word> {
    let mut out = Vec::new();
    let mut b = boxes.as_chunks::<9>().0.iter();
    for (line, l) in text.split('\n').enumerate() {
        for t in l.split(' ').filter(|t| !t.is_empty()) {
            let Some(c) = b.next() else { return out };
            let f = |i: usize| f32::from(u16::from_le_bytes([c[i], c[i + 1]])) / 65535.0;
            out.push(Word { text: t.to_string(), x: f(0), y: f(2), w: f(4), h: f(6), conf: c[8], line: line as u32 });
        }
    }
    out
}

/// Where the wanted terms occur, as word numbers. The last piece of a term may be the start of a word.
pub fn matches(words: &[Word], terms: &[Vec<String>]) -> Vec<usize> {
    let mut flat: Vec<(String, usize)> = Vec::new();
    for (i, w) in words.iter().enumerate() {
        flat.extend(tokens(&w.text).into_iter().map(|t| (t, i)));
    }
    let mut hit = Vec::new();
    for t in terms.iter().filter(|t| !t.is_empty()) {
        for s in 0..flat.len() {
            let fits = t.iter().enumerate().all(|(k, want)| flat.get(s + k).is_some_and(|(have, _)| if k + 1 == t.len() { have.starts_with(want) } else { have == want }));
            if fits {
                hit.extend(flat[s..s + t.len()].iter().map(|f| f.1));
            }
        }
    }
    hit.sort_unstable();
    hit.dedup();
    hit
}

/// A short stretch of text around the first match, with the matching words marked.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Snippet {
    /// Text and whether it matched, alternating as needed.
    pub parts: Vec<(String, bool)>,
}

pub fn snippet(words: &[Word], hits: &[usize], around: usize) -> Option<Snippet> {
    let first = *hits.first()?;
    let from = first.saturating_sub(around / 3);
    let to = (from + around).min(words.len());
    let mut parts: Vec<(String, bool)> = Vec::new();
    if from > 0 {
        parts.push(("… ".into(), false));
    }
    for (i, w) in words.iter().enumerate().take(to).skip(from) {
        let on = hits.binary_search(&i).is_ok();
        match parts.last_mut() {
            Some((s, o)) if *o == on => {
                s.push_str(&w.text);
                s.push(' ');
            }
            _ => parts.push((format!("{} ", w.text), on)),
        }
    }
    if to < words.len() {
        parts.push(("…".into(), false));
    }
    Some(Snippet { parts })
}

#[cfg(test)]
mod tests {
    use super::*;

    pub fn words(s: &str) -> Vec<Word> {
        s.lines().enumerate().flat_map(|(l, t)| t.split_whitespace().enumerate().map(move |(i, w)| Word { text: w.into(), x: i as f32 * 0.1, y: l as f32 * 0.05, w: 0.08, h: 0.02, conf: 90, line: l as u32 })).collect()
    }

    #[test]
    fn storing_keeps_words_and_boxes_together() {
        let w = words("Northmoor Energy Ltd\nTotal due £84.20\n\nzażółć");
        let back = unpack(&join(&w), &pack(&w));
        assert_eq!(back.len(), w.len());
        for (a, b) in w.iter().zip(&back) {
            assert_eq!(a.text, b.text);
            assert!((a.x - b.x).abs() < 0.0001 && (a.y - b.y).abs() < 0.0001);
        }
        assert_eq!(back[2].line, back[0].line);
        assert_ne!(back[3].line, back[0].line);
    }

    #[test]
    fn finds_words_phrases_and_beginnings_without_accents() {
        let w = words("Die Straße nach Łódź, Rechnung Nr. 10-432");
        let t = |s: &str| tokens(s);
        assert_eq!(matches(&w, &[t("strasse")]), [1]);
        assert_eq!(matches(&w, &[t("lodz")]), [3]);
        assert_eq!(matches(&w, &[t("rech")]), [4]);
        assert_eq!(matches(&w, &[t("nr 10-432")]), [5, 6]);
        assert!(matches(&w, &[t("nach rechnung")]).is_empty());
        let s = snippet(&w, &[4], 6).unwrap();
        assert!(s.parts.iter().any(|p| p.1 && p.0.trim() == "Rechnung"));
    }
}
