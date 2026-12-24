// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum
//! Everything that depends on the operating system.
use crate::core::imaging::Grey;
use crate::core::text::Word;
use crate::error::Res;
use serde::{Deserialize, Serialize};
use std::sync::atomic::AtomicBool;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScannerInfo {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanSettings {
    pub scanner: String,
    /// `glass`, `feeder` or `both` for the feeder with both sides.
    pub from: String,
    pub dpi: u32,
    pub colour: bool,
}

pub trait Scanner: Send + Sync {
    fn list(&self) -> Res<Vec<ScannerInfo>>;
    /// Pages as they come out of the scanner, in a common picture format.
    fn scan(&self, s: &ScanSettings, stop: &AtomicBool, page: &mut dyn FnMut(Vec<u8>)) -> Res<()>;
}

#[cfg(windows)]
mod ocr;
#[cfg(windows)]
mod snap;
#[cfg(windows)]
mod wia;

#[cfg(debug_assertions)]
mod standin;

/// Tests set FILEWREN_PRETEND_SCANNER to a folder of pictures. Release builds have no such switch.
pub fn scanner() -> Box<dyn Scanner> {
    #[cfg(debug_assertions)]
    if let Some(p) = std::env::var_os("FILEWREN_PRETEND_SCANNER") {
        return Box::new(standin::Pretend(p.into()));
    }
    #[cfg(windows)]
    return Box::new(wia::Wia);
    #[cfg(not(windows))]
    return Box::new(NoScanner);
}

#[cfg(not(windows))]
struct NoScanner;
#[cfg(not(windows))]
impl Scanner for NoScanner {
    fn list(&self) -> Res<Vec<ScannerInfo>> {
        Ok(vec![])
    }
    fn scan(&self, _: &ScanSettings, _: &AtomicBool, _: &mut dyn FnMut(Vec<u8>)) -> Res<()> {
        Err(crate::error::AppError::new("scanner", "Scanning is only available on Windows.", "Add a scanned file instead."))
    }
}

/// Languages that Windows itself can read: tag and name.
pub fn ocr_languages() -> Vec<(String, String)> {
    #[cfg(windows)]
    return ocr::languages();
    #[cfg(not(windows))]
    return vec![];
}

pub fn ocr_read(g: &Grey, tag: &str) -> Res<Vec<Word>> {
    #[cfg(windows)]
    return ocr::read(g, tag);
    #[cfg(not(windows))]
    {
        let _ = (g, tag);
        Err(crate::error::AppError::new("ocr", "This language can only be read on Windows.", "Choose one of the built-in languages."))
    }
}

/// Offer the system's window layouts over the drawn maximise button.
pub fn snap_button(w: &tauri::WebviewWindow) {
    #[cfg(windows)]
    {
        use tauri::Emitter;
        if let Ok(h) = w.hwnd() {
            let app = w.clone();
            snap::attach(h.0 as isize, Box::new(move |on| { let _ = app.emit("maximise-hover", on); }));
        }
    }
    #[cfg(not(windows))]
    let _ = w;
}
