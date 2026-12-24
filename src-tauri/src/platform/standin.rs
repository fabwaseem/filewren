// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum
//! A pretend scanner for development: hands out the pictures in a folder, one page at a time.
use super::{ScanSettings, Scanner, ScannerInfo};
use crate::error::{AppError, Res};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

pub struct Pretend(pub PathBuf);

impl Scanner for Pretend {
    fn list(&self) -> Res<Vec<ScannerInfo>> {
        if self.0.join("none").exists() {
            return Ok(vec![]);
        }
        Ok(vec![ScannerInfo { id: "pretend".into(), name: "Pretend scanner".into() }])
    }
    fn scan(&self, s: &ScanSettings, stop: &AtomicBool, page: &mut dyn FnMut(Vec<u8>)) -> Res<()> {
        let mut f: Vec<_> = std::fs::read_dir(&self.0)?.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "jpg")).collect();
        f.sort();
        if s.from == "glass" {
            f.truncate(1);
        }
        for (i, p) in f.iter().enumerate() {
            std::thread::sleep(std::time::Duration::from_millis(400));
            if stop.load(Ordering::Relaxed) {
                return Err(AppError::cancelled());
            }
            if i == 1 && self.0.join("jam").exists() {
                return Err(AppError::new("scanner", "Paper is stuck in the scanner.", "Clear it, then scan the remaining pages. The pages scanned so far were kept."));
            }
            page(std::fs::read(p)?);
        }
        Ok(())
    }
}
