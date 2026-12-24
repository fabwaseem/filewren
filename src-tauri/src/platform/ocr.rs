// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum
//! Languages installed in Windows, for scripts the built-in language files do not cover.
use crate::core::imaging::Grey;
use crate::core::text::Word;
use crate::error::{AppError, Res};
use windows::Globalization::Language;
use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Storage::Streams::DataWriter;
use windows::core::{HSTRING, Result};

fn fail(e: windows::core::Error) -> AppError {
    tracing::error!(%e, "windows ocr");
    AppError::new("ocr", "Windows could not read text in this language.", "Check that its text recognition is installed under Windows Settings, Time & language.")
}

pub fn languages() -> Vec<(String, String)> {
    let get = || -> Result<Vec<_>> { OcrEngine::AvailableRecognizerLanguages()?.into_iter().map(|l| Ok((l.LanguageTag()?.to_string(), l.DisplayName()?.to_string()))).collect() };
    get().unwrap_or_default()
}

pub fn read(g: &Grey, tag: &str) -> Res<Vec<Word>> {
    let max = OcrEngine::MaxImageDimension().unwrap_or(2600) as usize;
    let k = g.w.max(g.h).div_ceil(max).max(1);
    let (w, h) = (g.w / k, g.h / k);
    let px: Vec<u8> = (0..h).flat_map(|y| (0..w).map(move |x| (x, y))).map(|(x, y)| g.px[y * k * g.w + x * k]).collect();
    let run = || -> Result<Vec<Word>> {
        let engine = OcrEngine::TryCreateFromLanguage(&Language::CreateLanguage(&HSTRING::from(tag))?)?;
        let d = DataWriter::new()?;
        d.WriteBytes(&px)?;
        let b = SoftwareBitmap::CreateCopyFromBuffer(&d.DetachBuffer()?, BitmapPixelFormat::Gray8, w as i32, h as i32)?;
        let mut out = Vec::new();
        for (line, l) in engine.RecognizeAsync(&b)?.join()?.Lines()?.into_iter().enumerate() {
            for x in l.Words()? {
                let r = x.BoundingRect()?;
                // Windows does not say how sure it is.
                out.push(Word { text: x.Text()?.to_string(), x: r.X / w as f32, y: r.Y / h as f32, w: r.Width / w as f32, h: r.Height / h as f32, conf: 75, line: line as u32 });
            }
        }
        Ok(out)
    };
    run().map_err(fail)
}
