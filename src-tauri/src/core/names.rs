// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum
//! Folder and file names that read well in a file manager and work on Windows, macOS and Linux alike.

const RESERVED: &[&str] = &["con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8", "com9", "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9"];

/// The longest file name we write, without the ending. Leaves room for the folders within 260 characters.
pub const MAX_STEM: usize = 110;

/// One safe path part. Never empty, never able to climb out of its folder.
pub fn clean(s: &str, max: usize) -> String {
    let mut out = String::new();
    for c in s.chars() {
        let c = match c {
            '/' | '\\' | '|' => '-',
            ':' => ' ',
            '"' => '\'',
            '<' | '>' | '?' | '*' => ' ',
            // Direction marks could disguise a file ending.
            c if c.is_control() || matches!(c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}') => ' ',
            c => c,
        };
        if c.is_whitespace() {
            if !out.ends_with(' ') && !out.is_empty() {
                out.push(' ');
            }
        } else {
            out.push(c);
        }
    }
    let mut t: String = out.chars().take(max).collect();
    t = t.trim_matches(|c| c == ' ' || c == '.').to_string();
    let base = t.split('.').next().unwrap_or("").trim_end().to_lowercase();
    if RESERVED.contains(&base.as_str()) {
        t.insert(0, '_');
    }
    if t.is_empty() { "Untitled".into() } else { t }
}

#[derive(Default)]
pub struct Parts<'a> {
    pub date: Option<&'a str>,
    pub sender: Option<&'a str>,
    pub kind: Option<&'a str>,
    pub title: Option<&'a str>,
    pub fallback: &'a str,
}

/// `2026-03-14 Northmoor Energy - Bill - Spring quarter`
pub fn document(p: &Parts) -> String {
    let words: Vec<&str> = [p.sender, p.kind, p.title].into_iter().flatten().map(str::trim).filter(|s| !s.is_empty()).collect();
    let body = if words.is_empty() { p.fallback.to_string() } else { words.join(" - ") };
    match p.date {
        // A scan already called "2026-03-14 letter" keeps one date, not two.
        Some(d) if !body.starts_with(d) => clean(&format!("{d} {body}"), MAX_STEM),
        _ => clean(&body, MAX_STEM),
    }
}

/// `name.pdf`, `name (2).pdf`, `name (3).pdf` and so on.
pub fn numbered(stem: &str, ext: &str, n: usize) -> String {
    let dot = if ext.is_empty() { "" } else { "." };
    if n < 2 { format!("{stem}{dot}{ext}") } else { format!("{stem} ({n}){dot}{ext}") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unsafe_names_become_harmless() {
        assert_eq!(clean("..\\..\\Windows/System32", 50), "-..-Windows-System32");
        assert_eq!(clean("Q1: \"best\" <offer>?", 50), "Q1 'best' offer");
        assert_eq!(clean("  ...  ", 50), "Untitled");
        assert_eq!(clean("CON", 50), "_CON");
        assert_eq!(clean("nul.txt", 50), "_nul.txt");
        assert_eq!(clean("invoice\u{202e}fdp.exe", 50), "invoice fdp.exe");
        assert_eq!(clean("Straße Łódź é", 50), "Straße Łódź é");
        assert_eq!(clean(&"ä".repeat(400), 110).chars().count(), 110);
    }

    #[test]
    fn documents_read_well() {
        let p = Parts { date: Some("2026-03-14"), sender: Some("Northmoor Energy"), kind: Some("Bill"), title: None, fallback: "scan0001" };
        assert_eq!(document(&p), "2026-03-14 Northmoor Energy - Bill");
        assert_eq!(document(&Parts { fallback: "scan0001", ..Default::default() }), "scan0001");
        assert_eq!(document(&Parts { date: Some("2026-03-14"), fallback: "2026-03-14 letter", ..Default::default() }), "2026-03-14 letter");
        assert_eq!(numbered("a", "pdf", 1), "a.pdf");
        assert_eq!(numbered("a", "pdf", 3), "a (3).pdf");
    }
}
