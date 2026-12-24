// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum
//! Page pictures: turning, straightening, spotting blank sides and separator sheets.
use crate::error::{AppError, Res};

/// Blue, green, red, unused; rows from the top.
#[derive(Debug, Clone)]
pub struct Picture {
    pub w: u32,
    pub h: u32,
    pub px: Vec<[u8; 4]>,
}

pub struct Grey {
    pub w: usize,
    pub h: usize,
    pub px: Vec<u8>,
}

/// What a separator sheet says in its code.
pub const SEPARATOR: &str = "FILEWREN:SPLIT:1";

const WHITE: [u8; 4] = [255; 4];

impl Picture {
    pub fn from_bgrx(w: u32, h: u32, raw: &[u8]) -> Res<Picture> {
        let px = raw.as_chunks::<4>().0.to_vec();
        if px.len() != w as usize * h as usize {
            return Err(AppError::internal("picture size"));
        }
        Ok(Picture { w, h, px })
    }

    pub fn from_rgb(i: &image::RgbImage) -> Picture {
        Picture { w: i.width(), h: i.height(), px: i.pixels().map(|p| [p.0[2], p.0[1], p.0[0], 255]).collect() }
    }

    pub fn to_rgb(&self) -> image::RgbImage {
        image::RgbImage::from_raw(self.w, self.h, self.px.iter().flat_map(|p| [p[2], p[1], p[0]]).collect()).unwrap_or_default()
    }

    /// Quarter turns clockwise.
    pub fn turned(self, degrees: i32) -> Picture {
        let (w, h) = (self.w as usize, self.h as usize);
        match degrees.rem_euclid(360) {
            90 => {
                let mut px = Vec::with_capacity(w * h);
                for x in 0..w {
                    for y in (0..h).rev() {
                        px.push(self.px[y * w + x]);
                    }
                }
                Picture { w: self.h, h: self.w, px }
            }
            180 => Picture { px: self.px.into_iter().rev().collect(), ..self },
            270 => {
                let mut px = Vec::with_capacity(w * h);
                for x in (0..w).rev() {
                    for y in 0..h {
                        px.push(self.px[y * w + x]);
                    }
                }
                Picture { w: self.h, h: self.w, px }
            }
            _ => self,
        }
    }

    /// Turn by a small angle around the middle, keeping the size. Positive is clockwise.
    pub fn straightened(self, degrees: f32) -> Picture {
        if degrees.abs() < 0.05 {
            return self;
        }
        let (s, c) = degrees.to_radians().sin_cos();
        let (w, h) = (self.w as i32, self.h as i32);
        let (cx, cy) = (w as f32 / 2.0, h as f32 / 2.0);
        let mut out = Vec::with_capacity(self.px.len());
        let at = |x: i32, y: i32| -> [u8; 4] { if x < 0 || y < 0 || x >= w || y >= h { WHITE } else { self.px[(y * w + x) as usize] } };
        for y in 0..h {
            let dy = y as f32 + 0.5 - cy;
            for x in 0..w {
                let dx = x as f32 + 0.5 - cx;
                // Look up where this pixel came from.
                let fx = c * dx + s * dy + cx - 0.5;
                let fy = -s * dx + c * dy + cy - 0.5;
                let (x0, y0) = (fx.floor(), fy.floor());
                let (ax, ay) = (((fx - x0) * 256.0) as u32, ((fy - y0) * 256.0) as u32);
                let (x0, y0) = (x0 as i32, y0 as i32);
                let (a, b, d, e) = (at(x0, y0), at(x0 + 1, y0), at(x0, y0 + 1), at(x0 + 1, y0 + 1));
                let mut p = WHITE;
                for i in 0..3 {
                    let t = u32::from(a[i]) * (256 - ax) + u32::from(b[i]) * ax;
                    let u = u32::from(d[i]) * (256 - ax) + u32::from(e[i]) * ax;
                    p[i] = ((t * (256 - ay) + u * ay) >> 16) as u8;
                }
                out.push(p);
            }
        }
        Picture { w: self.w, h: self.h, px: out }
    }

    pub fn grey(&self) -> Grey {
        Grey { w: self.w as usize, h: self.h as usize, px: self.px.iter().map(|p| ((u32::from(p[2]) * 77 + u32::from(p[1]) * 150 + u32::from(p[0]) * 29) >> 8) as u8).collect() }
    }

    /// Average down to at most `width` pixels across.
    pub fn small(&self, width: u32) -> Picture {
        if self.w <= width {
            return self.clone();
        }
        let h = (u64::from(self.h) * u64::from(width) / u64::from(self.w)).max(1) as u32;
        Picture::from_rgb(&image::imageops::thumbnail(&self.to_rgb(), width, h))
    }

    /// An uncompressed BMP: no encoding time, and the web view decodes it off its main thread.
    pub fn into_bmp(self) -> Vec<u8> {
        let size = self.px.len() as u32 * 4;
        let mut o = Vec::with_capacity(size as usize + 54);
        o.extend(b"BM");
        o.extend((size + 54).to_le_bytes());
        o.extend([0; 4]);
        o.extend(54u32.to_le_bytes());
        o.extend(40u32.to_le_bytes());
        o.extend((self.w as i32).to_le_bytes());
        o.extend((-(self.h as i32)).to_le_bytes());
        o.extend(1u16.to_le_bytes());
        o.extend(32u16.to_le_bytes());
        o.extend([0; 24]);
        o.extend(self.px.as_flattened());
        o
    }

    pub fn jpeg(&self, quality: u8) -> Res<Vec<u8>> {
        let mut v = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut v, quality).encode_image(&self.to_rgb()).map_err(AppError::internal)?;
        Ok(v)
    }
}

impl Grey {
    /// Shrink by averaging whole blocks.
    fn shrink(&self, width: usize) -> Grey {
        let k = (self.w / width).max(1);
        if k == 1 {
            return Grey { w: self.w, h: self.h, px: self.px.clone() };
        }
        let (w, h) = (self.w / k, self.h / k);
        let mut px = Vec::with_capacity(w * h);
        for y in 0..h {
            for x in 0..w {
                let mut s = 0u32;
                for r in 0..k {
                    let i = (y * k + r) * self.w + x * k;
                    s += self.px[i..i + k].iter().map(|v| u32::from(*v)).sum::<u32>();
                }
                px.push((s / (k * k) as u32) as u8);
            }
        }
        Grey { w, h, px }
    }

    /// The brightness of the paper itself.
    fn paper(&self) -> u8 {
        let mut n = [0usize; 256];
        self.px.iter().for_each(|v| n[*v as usize] += 1);
        let want = self.px.len() * 7 / 10;
        let mut seen = 0;
        for v in (0..256).rev() {
            seen += n[v];
            if seen * 10 >= want {
                return v as u8;
            }
        }
        255
    }
}

/// Share of the page covered by ink. Edges, dust and print showing through from the back do not count.
pub fn ink(g: &Grey) -> f32 {
    let g = g.shrink(600);
    let limit = g.paper().saturating_sub(70);
    let (mx, my) = (g.w / 25, g.h / 25);
    let mut n = 0usize;
    for y in my.max(1)..g.h.saturating_sub(my.max(1)) {
        for x in mx.max(1)..g.w.saturating_sub(mx.max(1)) {
            let i = y * g.w + x;
            if g.px[i] < limit {
                let near = [i - 1, i + 1, i - g.w, i + g.w].iter().filter(|j| g.px[**j] < limit).count();
                n += usize::from(near >= 2);
            }
        }
    }
    n as f32 / (g.w * g.h).max(1) as f32
}

/// Below this a side is blank without looking further.
pub const SURELY_BLANK: f32 = 0.00004;
/// Below this it is blank if the reader finds no words either.
pub const MAYBE_BLANK: f32 = 0.0012;

/// How far lines of text lean, in degrees. Positive means they run downhill to the right.
pub fn skew(g: &Grey) -> f32 {
    let g = g.shrink(900);
    let limit = g.paper().saturating_sub(60);
    let (mx, my) = (g.w / 30, g.h / 30);
    let mut dark: Vec<(f32, f32)> = Vec::new();
    for y in my..g.h.saturating_sub(my) {
        for x in mx..g.w.saturating_sub(mx) {
            if g.px[y * g.w + x] < limit {
                dark.push((x as f32, y as f32));
            }
        }
    }
    if dark.len() < 400 {
        return 0.0;
    }
    let step = (dark.len() / 40_000).max(1);
    let pts: Vec<(f32, f32)> = dark.into_iter().step_by(step).collect();
    let pad = (g.w as f32 * 0.2) as usize + 4;
    let mut bins = vec![0u32; g.h + pad * 2];
    // Straight lines of text give a profile with sharp steps.
    let mut score = |deg: f32| -> f64 {
        bins.fill(0);
        let t = deg.to_radians().tan();
        for (x, y) in &pts {
            let r = (y - x * t + g.w as f32 * 0.5 * t) as i32 + pad as i32;
            if let Some(b) = bins.get_mut(r.max(0) as usize) {
                *b += 1;
            }
        }
        bins.windows(2).map(|w| (f64::from(w[0]) - f64::from(w[1])).powi(2)).sum()
    };
    let mut best = (score(0.0), 0.0f32);
    let level = best.0;
    let mut i = -20;
    while i <= 20 {
        let d = i as f32 * 0.5;
        let s = score(d);
        if s > best.0 {
            best = (s, d);
        }
        i += 1;
    }
    let mid = best.1;
    for i in -9..=9 {
        let d = mid + i as f32 * 0.05;
        let s = score(d);
        if s > best.0 {
            best = (s, d);
        }
    }
    if best.0 < level * 1.08 || best.1.abs() < 0.15 || best.1.abs() > 9.9 { 0.0 } else { best.1 }
}

/// Does this side carry the code of a separator sheet? Works at any turn.
pub fn is_separator(g: &Grey) -> bool {
    let g = g.shrink(800);
    let mut p = rqrr::PreparedImage::prepare_from_greyscale(g.w, g.h, |x, y| g.px[y * g.w + x]);
    p.detect_grids().into_iter().any(|q| q.decode().is_ok_and(|(_, s)| s == SEPARATOR))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// White paper with rows of dark "words".
    fn print(w: u32, h: u32) -> Picture {
        let mut p = Picture { w, h, px: vec![[250, 250, 250, 255]; (w * h) as usize] };
        for row in (h / 10..h * 9 / 10).step_by(28) {
            for y in row..row + 9 {
                for x in w / 8..w * 7 / 8 {
                    if (x / 23) % 4 != 0 {
                        p.px[(y * w + x) as usize] = [30, 30, 30, 255];
                    }
                }
            }
        }
        p
    }

    #[test]
    fn turning_four_times_changes_nothing() {
        let mut p = print(60, 90);
        p.px[5] = [1, 2, 3, 255];
        let q = p.clone().turned(90);
        assert_eq!((q.w, q.h), (90, 60));
        assert_eq!(q.px[5 * 90 + 89], [1, 2, 3, 255], "the top left corner goes to the top right");
        assert_eq!(q.turned(270).px, p.px);
        assert_eq!(p.clone().turned(180).turned(180).px, p.px);
    }

    #[test]
    fn finds_and_undoes_a_lean() {
        for lean in [-4.0f32, -1.3, 0.6, 2.5, 7.0] {
            let p = print(1240, 1754).straightened(lean);
            let found = skew(&p.grey());
            assert!((found - lean).abs() < 0.12, "leaned {lean}, found {found}");
            assert!(skew(&p.straightened(-found).grey()).abs() < 0.2);
        }
        assert_eq!(skew(&print(1240, 1754).grey()), 0.0);
    }

    #[test]
    fn blank_sides() {
        let mut p = Picture { w: 1240, h: 1754, px: vec![[238, 243, 246, 255]; 1240 * 1754] };
        assert!(ink(&p.grey()) < SURELY_BLANK);
        // Dust, a dark scanner edge and faint print from the other side.
        for i in 0..60 {
            p.px[i * 31_337 % (1240 * 1754)] = [0, 0, 0, 255];
        }
        for y in 0..1754 {
            for x in 0..14 {
                p.px[y * 1240 + x] = [10, 10, 10, 255];
            }
        }
        for y in (300..1400).step_by(30) {
            for x in 200..1000 {
                p.px[y * 1240 + x] = [212, 216, 218, 255];
            }
        }
        assert!(ink(&p.grey()) < SURELY_BLANK);
        assert!(ink(&print(1240, 1754).grey()) > 0.05);
    }

    #[test]
    fn separator_sheets_are_recognised_at_any_turn() {
        let code = qrcode::QrCode::new(SEPARATOR).unwrap();
        let (n, c) = (code.width(), code.to_colors());
        let mut p = Picture { w: 1240, h: 1754, px: vec![[250, 250, 250, 255]; 1240 * 1754] };
        for y in 0..n * 12 {
            for x in 0..n * 12 {
                if c[(y / 12) * n + x / 12] == qrcode::Color::Dark {
                    p.px[(y + 500) * 1240 + x + 400] = [20, 20, 20, 255];
                }
            }
        }
        for t in [0, 90, 180, 270] {
            assert!(is_separator(&p.clone().straightened(2.0).turned(t).grey()), "{t}");
        }
        assert!(!is_separator(&print(1240, 1754).grey()));
    }
}
