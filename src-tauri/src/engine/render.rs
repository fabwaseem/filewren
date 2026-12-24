// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum
//! One thread owns PDFium and the documents that are open in it. Work arrives in two lanes; the page
//! somebody is looking at goes before background reading.
use crate::core::imaging::Picture;
use crate::core::text::Word;
use crate::error::{AppError, Res};
use image::ImageDecoder;
use pdfium_render::prelude::*;
use std::collections::VecDeque;
use std::io::Cursor;
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Lane {
    /// Newest first: what is on screen now beats what scrolled past.
    View,
    Reading,
}

pub enum Source {
    Pdf(PdfDocument<'static>),
    /// A photo or a TIFF with several pages. The last decoded page is kept.
    Image { bytes: Arc<Vec<u8>>, ext: String, count: usize, last: Option<(usize, Picture)> },
}

pub struct Ctx {
    pdfium: Result<&'static Pdfium, AppError>,
    /// Most recently used last.
    open: Vec<(u64, Source)>,
}

type Job = Box<dyn FnOnce(&mut Ctx) + Send>;

#[derive(Default)]
struct Queue {
    view: Vec<Job>,
    reading: VecDeque<Job>,
}

#[derive(Clone)]
pub struct Renderer(Arc<(Mutex<Queue>, Condvar)>);

/// How many documents stay open at once.
const OPEN: usize = 6;
/// The page library under the name each system gives it.
pub const PDFIUM: &str = if cfg!(windows) {
    "pdfium.dll"
} else if cfg!(target_os = "macos") {
    "libpdfium.dylib"
} else {
    "libpdfium.so"
};
const MAX_PIXELS: f64 = 40e6;

fn pdf_error(e: PdfiumError) -> AppError {
    match e {
        PdfiumError::PdfiumLibraryInternalError(PdfiumInternalError::PasswordError) => AppError::new("password", "This PDF is protected with a password.", "Enter the password to read it."),
        e => AppError::damaged(format!("{e:?}")),
    }
}

impl Renderer {
    pub fn start(library: PathBuf) -> Renderer {
        let q = Arc::new((Mutex::new(Queue::default()), Condvar::new()));
        let q2 = q.clone();
        let spawned = std::thread::Builder::new().name("pages".into()).stack_size(16 << 20).spawn(move || {
            let pdfium = Pdfium::bind_to_library(&library).map(|b| &*Box::leak(Box::new(Pdfium::new(b)))).map_err(|e| {
                tracing::error!(?e, path = %library.display(), "pdfium");
                AppError::new("engine", "The page viewer (PDFium) could not be started.", "Reinstall Filewren to restore the missing file.")
            });
            let mut ctx = Ctx { pdfium, open: Vec::new() };
            loop {
                let job = {
                    let Ok(mut g) = q2.0.lock() else { return };
                    loop {
                        if let Some(j) = g.view.pop().or_else(|| g.reading.pop_front()) {
                            break j;
                        }
                        let Ok(n) = q2.1.wait(g) else { return };
                        g = n;
                    }
                };
                // A crash on one strange page must not take the viewer down.
                if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| job(&mut ctx))).is_err() {
                    tracing::error!("page job panicked");
                    ctx.open.clear();
                }
            }
        });
        if let Err(e) = spawned {
            tracing::error!(%e, "page thread");
        }
        Renderer(q)
    }

    /// Run on the page thread and wait. Never call this from the page thread itself.
    pub fn run<T: Send + 'static>(&self, lane: Lane, f: impl FnOnce(&mut Ctx) -> Res<T> + Send + 'static) -> Res<T> {
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        let job: Job = Box::new(move |c| {
            let _ = tx.send(f(c));
        });
        if let Ok(mut g) = self.0.0.lock() {
            match lane {
                Lane::View => g.view.push(job),
                Lane::Reading => g.reading.push_back(job),
            }
        }
        self.0.1.notify_one();
        rx.recv().unwrap_or_else(|_| Err(AppError::damaged("page job failed")))
    }

    /// Open the document if needed, then use it. `key` must change when the bytes do.
    pub fn with<T: Send + 'static>(&self, lane: Lane, key: u64, load: impl FnOnce() -> Res<(Vec<u8>, String, Option<String>)> + Send + 'static, f: impl FnOnce(&mut Source) -> Res<T> + Send + 'static) -> Res<T> {
        self.run(lane, move |c| {
            if let Some(i) = c.open.iter().position(|o| o.0 == key) {
                let o = c.open.remove(i);
                c.open.push(o);
            } else {
                let (bytes, ext, password) = load()?;
                let s = c.open_source(bytes, &ext, password.as_deref())?;
                if c.open.len() >= OPEN {
                    c.open.remove(0);
                }
                c.open.push((key, s));
            }
            let Some(s) = c.open.last_mut() else { return Err(AppError::internal("no document")) };
            f(&mut s.1)
        })
    }

    /// Forget open documents, for example when a drawer is locked.
    pub fn forget(&self, key: Option<u64>) {
        let _ = self.run(Lane::View, move |c| {
            c.open.retain(|o| key.is_some_and(|k| k != o.0));
            Ok(())
        });
    }
}

pub fn image_format(ext: &str) -> Option<image::ImageFormat> {
    Some(match ext {
        "jpg" | "jpeg" => image::ImageFormat::Jpeg,
        "png" => image::ImageFormat::Png,
        "webp" => image::ImageFormat::WebP,
        "bmp" => image::ImageFormat::Bmp,
        "gif" => image::ImageFormat::Gif,
        "tif" | "tiff" => image::ImageFormat::Tiff,
        _ => return None,
    })
}

impl Ctx {
    fn open_source(&self, bytes: Vec<u8>, ext: &str, password: Option<&str>) -> Res<Source> {
        if image_format(ext).is_some() {
            let count = if ext.starts_with("tif") { tiff_pages(&bytes)? } else { 1 };
            return Ok(Source::Image { bytes: Arc::new(bytes), ext: ext.into(), count, last: None });
        }
        let d = self.pdfium.clone()?.load_pdf_from_byte_vec(bytes, password).map_err(|e| {
            let e = pdf_error(e);
            if e.code == "password" && password.is_some() { AppError::new("password_wrong", "That password does not open this PDF.", "Check capital letters and try again.") } else { e }
        })?;
        if d.pages().is_empty() {
            return Err(AppError::new("no_pages", "This PDF has no pages.", "The original is kept. Open it in another program to check it."));
        }
        Ok(Source::Pdf(d))
    }
}

fn tiff_error(e: tiff::TiffError) -> AppError {
    AppError::damaged(e)
}

fn tiff_pages(b: &[u8]) -> Res<usize> {
    let mut d = tiff::decoder::Decoder::new(Cursor::new(b)).map_err(tiff_error)?;
    let mut n = 1;
    while d.more_images() && n < 5000 {
        d.next_image().map_err(tiff_error)?;
        n += 1;
    }
    Ok(n)
}

fn tiff_page(b: &[u8], n: usize) -> Res<Picture> {
    use tiff::ColorType as C;
    use tiff::decoder::DecodingResult as R;
    let mut d = tiff::decoder::Decoder::new(Cursor::new(b)).map_err(tiff_error)?;
    d.seek_to_image(n).map_err(tiff_error)?;
    let (w, h) = d.dimensions().map_err(tiff_error)?;
    if f64::from(w) * f64::from(h) > 200e6 {
        return Err(AppError::damaged("tiff too large"));
    }
    let color = d.colortype().map_err(tiff_error)?;
    let data: Vec<u8> = match d.read_image().map_err(tiff_error)? {
        R::U8(v) => v,
        R::U16(v) => v.into_iter().map(|x| (x >> 8) as u8).collect(),
        _ => return Err(AppError::damaged("tiff sample type")),
    };
    let px: Vec<[u8; 4]> = match color {
        C::Gray(1) => {
            let row = (w as usize).div_ceil(8);
            (0..h as usize).flat_map(|y| { let data = &data; (0..w as usize).map(move |x| { let v = if data.get(y * row + x / 8).copied().unwrap_or(255) >> (7 - x % 8) & 1 == 1 { 255 } else { 0 }; [v, v, v, 255] }) }).collect()
        }
        C::Gray(_) => data.iter().map(|v| [*v, *v, *v, 255]).collect(),
        C::GrayA(_) => data.as_chunks::<2>().0.iter().map(|p| [p[0], p[0], p[0], 255]).collect(),
        C::RGB(_) => data.as_chunks::<3>().0.iter().map(|p| [p[2], p[1], p[0], 255]).collect(),
        C::RGBA(_) => data.as_chunks::<4>().0.iter().map(|p| [p[2], p[1], p[0], 255]).collect(),
        _ => return Err(AppError::damaged("tiff colours")),
    };
    if px.len() != w as usize * h as usize {
        return Err(AppError::damaged("tiff size"));
    }
    Ok(Picture { w, h, px })
}

fn decode(b: &[u8], ext: &str) -> Res<Picture> {
    let f = image_format(ext).ok_or_else(|| AppError::damaged(ext))?;
    let mut r = image::ImageReader::with_format(Cursor::new(b), f);
    let mut l = image::Limits::default();
    l.max_alloc = Some(1 << 30);
    r.limits(l);
    let mut d = r.into_decoder().map_err(AppError::damaged)?;
    let turn = d.orientation().unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut i = image::DynamicImage::from_decoder(d).map_err(AppError::damaged)?;
    i.apply_orientation(turn);
    // Transparent areas are paper, not black.
    if i.color().has_alpha() {
        let a = i.to_rgba8();
        let px = a.pixels().map(|p| { let t = u32::from(p.0[3]); let m = |v: u8| ((u32::from(v) * t + 255 * (255 - t)) / 255) as u8; [m(p.0[2]), m(p.0[1]), m(p.0[0]), 255] }).collect();
        return Ok(Picture { w: a.width(), h: a.height(), px });
    }
    Ok(Picture::from_rgb(&i.to_rgb8()))
}

impl Source {
    pub fn pages(&self) -> usize {
        match self {
            Source::Pdf(d) => d.pages().len() as usize,
            Source::Image { count, .. } => *count,
        }
    }

    fn page<'a>(d: &'a PdfDocument<'static>, n: usize) -> Res<PdfPage<'a>> {
        d.pages().get(n as PdfPageIndex).map_err(pdf_error)
    }

    /// Width and height in points. Pictures are assumed to be a page about as wide as A4.
    pub fn size(&mut self, n: usize) -> Res<(f32, f32)> {
        match self {
            Source::Pdf(d) => {
                let p = Self::page(d, n)?;
                Ok((p.width().value, p.height().value))
            }
            _ => {
                let p = self.picture(n)?;
                Ok((595.0, 595.0 * p.h as f32 / p.w.max(1) as f32))
            }
        }
    }

    fn picture(&mut self, n: usize) -> Res<&Picture> {
        let Source::Image { bytes, ext, last, .. } = self else { return Err(AppError::internal("not a picture")) };
        if last.as_ref().is_none_or(|l| l.0 != n) {
            let p = if ext.starts_with("tif") { tiff_page(bytes, n)? } else { decode(bytes, ext)? };
            *last = Some((n, p));
        }
        last.as_ref().map(|l| &l.1).ok_or_else(|| AppError::internal("picture"))
    }

    /// The page as it is in the original, `width` pixels across.
    pub fn draw(&mut self, n: usize, width: u32) -> Res<Picture> {
        if n >= self.pages() {
            return Err(AppError::missing());
        }
        match self {
            Source::Pdf(d) => {
                let p = Self::page(d, n)?;
                let (pw, ph) = (f64::from(p.width().value).max(1.0), f64::from(p.height().value).max(1.0));
                let mut w = f64::from(width.clamp(8, 10_000));
                let mut h = (w * ph / pw).max(1.0);
                if w * h > MAX_PIXELS {
                    let k = (MAX_PIXELS / (w * h)).sqrt();
                    w *= k;
                    h *= k;
                }
                let (w, h) = (w.round() as i32, h.round().max(1.0) as i32);
                let mut bmp = PdfBitmap::empty(w, h, PdfBitmapFormat::BGRx).map_err(pdf_error)?;
                // Reversed byte order would swap red and blue.
                let cfg = PdfRenderConfig::new().set_reverse_byte_order(false).set_fixed_size(w, h).set_clear_color(PdfColor::WHITE).clear_before_rendering(true).render_form_data(true).render_annotations(true).use_lcd_text_rendering(false);
                p.render_into_bitmap_with_config(&mut bmp, &cfg).map_err(pdf_error)?;
                Picture::from_bgrx(w as u32, h as u32, &bmp.as_raw_bytes())
            }
            _ => Ok(self.picture(n)?.small(width)),
        }
    }

    /// Words the PDF carries itself, placed on the page as shown.
    pub fn words(&mut self, n: usize) -> Res<Vec<Word>> {
        let Source::Pdf(d) = self else { return Ok(vec![]) };
        let p = Self::page(d, n)?;
        let t = p.text().map_err(pdf_error)?;
        let b = p.boundaries().crop().or_else(|_| p.boundaries().media()).map(|b| b.bounds).map_err(pdf_error)?;
        let (x0, y0) = (b.left().value, b.bottom().value);
        let (w, h) = ((b.right().value - x0).max(1.0), (b.top().value - y0).max(1.0));
        let turn = match p.rotation() {
            Ok(PdfPageRenderRotation::Degrees90) => 90,
            Ok(PdfPageRenderRotation::Degrees180) => 180,
            Ok(PdfPageRenderRotation::Degrees270) => 270,
            _ => 0,
        };
        let mut out: Vec<Word> = Vec::new();
        let mut line = 0u32;
        let mut cur: Option<(String, [f32; 4])> = None;
        let mut flush = |cur: &mut Option<(String, [f32; 4])>, line: u32| {
            if let Some((text, r)) = cur.take() {
                let (u0, u1) = ((r[0] - x0) / w, (r[2] - x0) / w);
                let (v0, v1) = (1.0 - (r[3] - y0) / h, 1.0 - (r[1] - y0) / h);
                let q = turn_box([u0, v0, u1, v1], turn);
                if q[2] > 0.0 && q[3] > 0.0 && q[0] < 1.0 && q[1] < 1.0 {
                    out.push(Word { text, x: q[0].max(0.0), y: q[1].max(0.0), w: (q[2] - q[0]).max(0.0), h: (q[3] - q[1]).max(0.0), conf: 100, line });
                }
            }
        };
        let mut base: Option<f32> = None;
        for c in t.chars().iter() {
            let s = c.unicode_string().unwrap_or_default();
            if s == "\r" || s == "\n" {
                flush(&mut cur, line);
                line += 1;
                base = None;
                continue;
            }
            if s.trim().is_empty() || s == "\0" || s == "\u{fffe}" || s == "\u{2}" {
                flush(&mut cur, line);
                continue;
            }
            let Ok(r) = c.loose_bounds().or_else(|_| c.tight_bounds()) else { continue };
            let r = [r.left().value, r.bottom().value, r.right().value, r.top().value];
            let tall = r[3] - r[1];
            if base.is_some_and(|y| turn % 180 == 0 && (y - r[1]).abs() > tall * 0.7) {
                flush(&mut cur, line);
                line += 1;
            }
            base = Some(r[1]);
            match &mut cur {
                // A gap wider than a third of the letter height starts a new word.
                Some((_, q)) if turn % 180 == 0 && r[0] - q[2] > tall * 0.33 => {
                    flush(&mut cur, line);
                    cur = Some((s, r));
                }
                Some((t, q)) => {
                    t.push_str(&s);
                    *q = [q[0].min(r[0]), q[1].min(r[1]), q[2].max(r[2]), q[3].max(r[3])];
                }
                None => cur = Some((s, r)),
            }
        }
        flush(&mut cur, line);
        Ok(out)
    }
}

/// A box in page fractions after turning the page clockwise.
pub fn turn_box(b: [f32; 4], degrees: i32) -> [f32; 4] {
    let [x0, y0, x1, y1] = b;
    match degrees.rem_euclid(360) {
        90 => [1.0 - y1, x0, 1.0 - y0, x1],
        180 => [1.0 - x1, 1.0 - y1, 1.0 - x0, 1.0 - y0],
        270 => [y0, 1.0 - x1, y1, 1.0 - x0],
        _ => b,
    }
}
