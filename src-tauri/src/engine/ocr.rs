// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum
//! Text recognition: Tesseract with its language files, or a language installed in Windows.
use crate::core::imaging::Grey;
use crate::core::text::Word;
use crate::error::{AppError, Res};
use serde::Serialize;
use std::path::PathBuf;
use tesseract_rs::TesseractAPI;

/// Language files that come with Filewren.
pub const BUILT_IN: &[(&str, &str)] = &[("eng", "English"), ("deu", "German"), ("fra", "French"), ("spa", "Spanish"), ("ita", "Italian"), ("nld", "Dutch"), ("por", "Portuguese"), ("pol", "Polish")];

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Language {
    /// `deu`, or `win:ja` for one that Windows reads.
    pub code: String,
    pub name: String,
    pub built_in: bool,
}

pub fn languages() -> Vec<Language> {
    let mut v: Vec<Language> = BUILT_IN.iter().map(|(c, n)| Language { code: c.to_string(), name: n.to_string(), built_in: true }).collect();
    let have = ["en", "de", "fr", "es", "it", "nl", "pt", "pl"];
    v.extend(crate::platform::ocr_languages().into_iter().filter(|(t, _)| !have.iter().any(|h| t.starts_with(h))).map(|(t, n)| Language { code: format!("win:{t}"), name: n, built_in: false }));
    v
}

pub struct Reader {
    data: PathBuf,
    /// Loaded language set and its engine.
    ready: Option<(String, TesseractAPI)>,
}

fn failed(e: impl std::fmt::Display) -> AppError {
    tracing::error!(%e, "text recognition");
    AppError::new("ocr", "The text in this document could not be recognised.", "Try “Read again” from the document menu. If it keeps failing, reinstall Filewren to restore its language files.")
}

impl Reader {
    pub fn new(data: PathBuf) -> Reader {
        Reader { data, ready: None }
    }

    pub fn read(&mut self, g: &Grey, languages: &[String]) -> Res<Vec<Word>> {
        if let Some(tag) = languages.first().and_then(|l| l.strip_prefix("win:")) {
            return crate::platform::ocr_read(g, tag);
        }
        let mut set: Vec<&str> = languages.iter().map(String::as_str).filter(|l| BUILT_IN.iter().any(|b| b.0 == *l)).collect();
        if set.is_empty() {
            set.push("eng");
        }
        let set = set.join("+");
        if self.ready.as_ref().is_none_or(|r| r.0 != set) {
            let api = TesseractAPI::new();
            api.init(&self.data, &set).map_err(failed)?;
            api.set_variable("tessedit_pageseg_mode", "3").map_err(failed)?;
            api.set_variable("debug_file", if cfg!(windows) { "NUL" } else { "/dev/null" }).map_err(failed)?;
            self.ready = Some((set, api));
        }
        let Some((_, api)) = &self.ready else { return Err(failed("engine")) };
        api.set_image(&g.px, g.w as i32, g.h as i32, 1, g.w as i32).map_err(failed)?;
        api.set_source_resolution((g.w as i32 * 10 / 83).clamp(70, 600)).map_err(failed)?;
        api.recognize().map_err(failed)?;
        let tsv = api.get_tsv_text(0).map_err(failed)?;
        let _ = api.clear();
        Ok(from_tsv(&tsv, g.w as f32, g.h as f32))
    }
}

fn from_tsv(tsv: &str, w: f32, h: f32) -> Vec<Word> {
    let mut out: Vec<Word> = Vec::new();
    let mut last = ("", "", "");
    let mut line = 0;
    for l in tsv.lines() {
        let c: Vec<&str> = l.splitn(12, '\t').collect();
        let (true, Some(text)) = (c.len() == 12 && c[0] == "5", c.get(11).map(|t| t.trim()).filter(|t| !t.is_empty())) else { continue };
        let n = |i: usize| c[i].parse::<f32>().unwrap_or(0.0);
        let conf = n(10);
        // Specks and picture edges come out as lone marks that nobody wrote.
        if conf < 12.0 || (conf < 40.0 && !text.chars().any(char::is_alphanumeric)) {
            continue;
        }
        let here = (c[2], c[3], c[4]);
        if here != last && !out.is_empty() {
            line += 1;
        }
        last = here;
        out.push(Word { text: text.to_string(), x: n(6) / w, y: n(7) / h, w: n(8) / w, h: n(9) / h, conf: conf.clamp(0.0, 99.0) as u8, line });
    }
    join_columns(out)
}

/// Words that stand side by side but were read as separate blocks, such as "Total due" and its amount,
/// belong on one line for anybody looking for the amount.
fn join_columns(words: Vec<Word>) -> Vec<Word> {
    let mut groups: Vec<Vec<Word>> = words.chunk_by(|a, b| a.line == b.line).map(<[Word]>::to_vec).collect();
    let span = |g: &[Word]| {
        let y = g.iter().map(|w| w.y + w.h / 2.0).sum::<f32>() / g.len() as f32;
        (y, g.iter().map(|w| w.x).fold(1.0, f32::min), g.iter().map(|w| w.x + w.w).fold(0.0, f32::max), g.iter().map(|w| w.h).fold(0.0, f32::max))
    };
    let mut i = 0;
    while i < groups.len() {
        let mut j = i + 1;
        while j < groups.len() {
            let (a, b) = (span(&groups[i]), span(&groups[j]));
            // Only short pieces: two columns of running text must stay apart.
            if (a.0 - b.0).abs() < a.3.min(b.3) * 0.4 && b.1 > a.2 && groups[j].len() <= 3 && groups[i].len() <= 9 {
                let g = groups.remove(j);
                groups[i].extend(g);
            } else {
                j += 1;
            }
        }
        i += 1;
    }
    groups.into_iter().enumerate().flat_map(|(l, g)| g.into_iter().map(move |w| Word { line: l as u32, ..w })).collect()
}

/// How convincing a reading is: letters in words the reader was sure of. Tesseract also reads lines that
/// run up or down the page, so words must be wider than tall to count. `aspect` is page width by height.
pub fn quality(words: &[Word], aspect: f32) -> f32 {
    words.iter().filter(|w| w.conf >= 60 && w.w * aspect > w.h && w.text.chars().filter(|c| c.is_alphabetic()).count() >= 4).map(|w| f32::from(w.conf) / 100.0 * w.text.chars().count().min(12) as f32).sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_rows_come_together_and_columns_stay_apart() {
        let t = "level\tpage\tblock\tpar\tline\tword\tleft\ttop\twidth\theight\tconf\ttext\n\
                 5\t1\t1\t1\t1\t1\t100\t100\t80\t20\t95\tTotal\n5\t1\t1\t1\t1\t2\t190\t100\t50\t20\t95\tdue\n\
                 5\t1\t1\t1\t2\t1\t100\t140\t80\t20\t95\tVAT\n\
                 5\t1\t2\t1\t1\t1\t800\t102\t90\t20\t91\t£84.20\n\
                 5\t1\t2\t1\t2\t1\t800\t141\t90\t20\t5\t~\n";
        let w = from_tsv(t, 1000.0, 1000.0);
        assert_eq!(crate::core::text::join(&w), "Total due £84.20\nVAT");
        assert!((w[0].x - 0.1).abs() < 0.001);
    }
}
