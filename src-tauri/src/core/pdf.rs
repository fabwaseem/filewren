// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum
//! Writing PDFs: a searchable copy, a bundle with a cover, parts of a split stack, separator sheets.
//! Nothing here ever writes to an original; every function takes bytes and returns new bytes.
use super::imaging::SEPARATOR;
use super::text::Word;
use crate::error::{AppError, Res};
use lopdf::{Dictionary, Document, Object, ObjectId, Stream, StringFormat, dictionary};
use std::collections::BTreeMap;

const REGULAR: &[u8] = include_bytes!("../../resources/fonts/Mulish-Regular.ttf");
const BOLD: &[u8] = include_bytes!("../../resources/fonts/Mulish-Bold.ttf");
const TYPED: &[u8] = include_bytes!("../../resources/fonts/CourierPrime-Regular.ttf");

/// How one page of the original should appear in the copy.
#[derive(Debug, Clone, Default)]
pub struct Side {
    pub rotation: i32,
    pub skew: f32,
    pub hidden: bool,
    /// Words to lay invisibly over the page. Empty if the page has its own text.
    pub words: Vec<Word>,
}

fn load(bytes: &[u8], password: Option<&str>) -> Res<Document> {
    let d = match password {
        Some(p) => Document::load_mem_with_options(bytes, lopdf::LoadOptions::with_password(p))?,
        None => Document::load_mem(bytes)?,
    };
    if d.is_encrypted() && password.is_none() {
        return Err(AppError::new("password", "This PDF is protected with a password.", "Open it once and enter the password."));
    }
    Ok(d)
}

fn save(mut d: Document) -> Res<Vec<u8>> {
    d.prune_objects();
    d.compress();
    let mut v = Vec::new();
    d.save_to(&mut v)?;
    Ok(v)
}

fn num(o: &Object) -> Option<f32> {
    match o {
        Object::Integer(i) => Some(*i as f32),
        Object::Real(r) => Some(*r as f32),
        _ => None,
    }
}

/// A page attribute, looked up through its parents.
fn inherited(d: &Document, page: ObjectId, key: &[u8]) -> Option<Object> {
    let mut id = page;
    for _ in 0..64 {
        let dict = d.get_dictionary(id).ok()?;
        if let Ok(v) = dict.get(key) {
            return d.dereference(v).ok().map(|x| x.1.clone());
        }
        id = dict.get(b"Parent").ok()?.as_reference().ok()?;
    }
    None
}

fn bounds(d: &Document, page: ObjectId) -> [f32; 4] {
    let of = |k: &[u8]| -> Option<[f32; 4]> {
        let Object::Array(a) = inherited(d, page, k)? else { return None };
        let v: Vec<f32> = a.iter().filter_map(|o| d.dereference(o).ok().and_then(|x| num(x.1))).collect();
        let v: [f32; 4] = v.try_into().ok()?;
        let r = [v[0].min(v[2]), v[1].min(v[3]), v[0].max(v[2]), v[1].max(v[3])];
        (r[2] - r[0] > 1.0 && r[3] - r[1] > 1.0).then_some(r)
    };
    let m = of(b"MediaBox").unwrap_or([0.0, 0.0, 612.0, 792.0]);
    match of(b"CropBox") {
        Some(c) => {
            let r = [c[0].max(m[0]), c[1].max(m[1]), c[2].min(m[2]), c[3].min(m[3])];
            if r[2] - r[0] > 1.0 && r[3] - r[1] > 1.0 { r } else { m }
        }
        None => m,
    }
}

type M = [f32; 6];
/// First `a`, then `b`.
fn then(a: M, b: M) -> M {
    [a[0] * b[0] + a[1] * b[2], a[0] * b[1] + a[1] * b[3], a[2] * b[0] + a[3] * b[2], a[2] * b[1] + a[3] * b[3], a[4] * b[0] + a[5] * b[2] + b[4], a[4] * b[1] + a[5] * b[3] + b[5]]
}

/// From the page's own space to the upright, straightened page with its corner at 0,0.
fn placing(b: [f32; 4], turn: i32, skew: f32) -> (M, f32, f32) {
    let (w, h) = (b[2] - b[0], b[3] - b[1]);
    let zero: M = [1.0, 0.0, 0.0, 1.0, -b[0], -b[1]];
    let (t, w, h): (M, f32, f32) = match turn.rem_euclid(360) {
        90 => ([0.0, -1.0, 1.0, 0.0, 0.0, w], h, w),
        180 => ([-1.0, 0.0, 0.0, -1.0, w, h], w, h),
        270 => ([0.0, 1.0, -1.0, 0.0, h, 0.0], h, w),
        _ => ([1.0, 0.0, 0.0, 1.0, 0.0, 0.0], w, h),
    };
    let mut m = then(zero, t);
    if skew != 0.0 {
        // `skew` is the lean of the text; turning counter to it in a space whose y points up.
        let (s, c) = skew.to_radians().sin_cos();
        let (cx, cy) = (w / 2.0, h / 2.0);
        m = then(then(m, [1.0, 0.0, 0.0, 1.0, -cx, -cy]), then([c, s, -s, c, 0.0, 0.0], [1.0, 0.0, 0.0, 1.0, cx, cy]));
    }
    (m, w, h)
}

/// A font without shapes: it only carries which characters stand where.
fn ghost_font(d: &mut Document) -> ObjectId {
    let cmap = "/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n/CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def\n/CMapName /Adobe-Identity-UCS def\n/CMapType 2 def\n1 begincodespacerange\n<0000> <FFFF>\nendcodespacerange\n1 beginbfrange\n<0000> <FFFF> <0000>\nendbfrange\nendcmap\nCMapName currentdict /CMap defineresource pop\nend\nend";
    let cmap = d.add_object(Stream::new(dictionary! {}, cmap.as_bytes().to_vec()));
    let desc = d.add_object(dictionary! { "Type" => "FontDescriptor", "FontName" => "GlyphLessFont", "Flags" => 5, "FontBBox" => vec![0.into(), 0.into(), 500.into(), 1000.into()], "ItalicAngle" => 0, "Ascent" => 1000, "Descent" => -1, "CapHeight" => 1000, "StemV" => 80 });
    let cid = d.add_object(dictionary! { "Type" => "Font", "Subtype" => "CIDFontType2", "BaseFont" => "GlyphLessFont", "CIDToGIDMap" => "Identity", "DW" => 500, "FontDescriptor" => desc, "CIDSystemInfo" => dictionary! { "Registry" => Object::string_literal("Adobe"), "Ordering" => Object::string_literal("Identity"), "Supplement" => 0 } });
    d.add_object(dictionary! { "Type" => "Font", "Subtype" => "Type0", "BaseFont" => "GlyphLessFont", "Encoding" => "Identity-H", "DescendantFonts" => vec![cid.into()], "ToUnicode" => cmap })
}

fn ghost_text(words: &[Word], w: f32, h: f32) -> String {
    let mut s = String::from("BT 3 Tr\n");
    for (i, x) in words.iter().enumerate() {
        let units: Vec<u16> = x.text.encode_utf16().collect();
        if units.is_empty() || x.w <= 0.0 {
            continue;
        }
        let size = (x.h * h).clamp(3.0, 200.0);
        let gap = words.get(i + 1).is_some_and(|n| n.line == x.line);
        let wide = x.w * w / (units.len() as f32 * 0.5 * size) * 100.0;
        let mut hex: String = units.iter().map(|u| format!("{u:04X}")).collect();
        if gap {
            hex.push_str("0020");
        }
        s.push_str(&format!("/FwGhost {size:.2} Tf {wide:.2} Tz 1 0 0 1 {:.2} {:.2} Tm <{hex}> Tj\n", x.x * w, (1.0 - x.y - x.h) * h + size * 0.18));
    }
    s + "ET\n"
}

/// A copy of a PDF with pages turned and straightened, blank sides left out and text laid over scans.
pub fn searchable(bytes: &[u8], password: Option<&str>, sides: &[Side]) -> Res<Vec<u8>> {
    let mut d = load(bytes, password)?;
    let pages: Vec<ObjectId> = d.get_pages().into_values().collect();
    if pages.len() != sides.len() {
        return Err(AppError::damaged("page count differs"));
    }
    let font = ghost_font(&mut d);
    let mut keep = Vec::new();
    for (id, side) in pages.iter().zip(sides) {
        if side.hidden {
            continue;
        }
        keep.push(*id);
        if side.rotation % 360 == 0 && side.skew == 0.0 && side.words.is_empty() {
            continue;
        }
        let own = inherited(&d, *id, b"Rotate").and_then(|o| num(&o)).unwrap_or(0.0) as i32;
        let (m, w, h) = placing(bounds(&d, *id), own + side.rotation, side.skew);
        let before = d.add_object(Stream::new(dictionary! {}, format!("q {:.6} {:.6} {:.6} {:.6} {:.4} {:.4} cm q\n", m[0], m[1], m[2], m[3], m[4], m[5]).into_bytes()));
        let after = d.add_object(Stream::new(dictionary! {}, format!("\nQ Q\n{}", if side.words.is_empty() { String::new() } else { ghost_text(&side.words, w, h) }).into_bytes()));
        let mut contents = vec![Object::Reference(before)];
        contents.extend(d.get_page_contents(*id).into_iter().map(Object::Reference));
        contents.push(after.into());
        // Resources may be shared with other pages, so this page gets its own copy.
        let mut res = match inherited(&d, *id, b"Resources") {
            Some(Object::Dictionary(r)) => r,
            _ => Dictionary::new(),
        };
        let mut fonts = match res.get(b"Font").ok().and_then(|f| d.dereference(f).ok()).map(|x| x.1.clone()) {
            Some(Object::Dictionary(f)) => f,
            _ => Dictionary::new(),
        };
        fonts.set("FwGhost", font);
        res.set("Font", fonts);
        let page = d.get_dictionary_mut(*id)?;
        page.set("Contents", contents);
        page.set("Resources", res);
        page.set("MediaBox", vec![0.into(), 0.into(), Object::Real(f64::from(w)), Object::Real(f64::from(h))]);
        page.set("Rotate", 0);
        for k in [&b"CropBox"[..], b"TrimBox", b"BleedBox", b"ArtBox"] {
            page.remove(k);
        }
        if m != [1.0, 0.0, 0.0, 1.0, 0.0, 0.0] {
            // Notes and links keep their old place, which no longer fits a page that moved.
            page.remove(b"Annots");
        }
    }
    if keep.is_empty() {
        return Err(AppError::new("all_blank", "Every page of this document is set aside as blank.", "Bring at least one page back first."));
    }
    let mut out = Document::with_version("1.7");
    let root = out.new_object_id();
    let ids = append(&mut out, root, d, &keep)?;
    finish(&mut out, root, ids);
    save(out)
}

/// Copy the given pages of `src` into `out`. Returns their new numbers.
fn append(out: &mut Document, root: ObjectId, mut src: Document, pages: &[ObjectId]) -> Res<Vec<ObjectId>> {
    for id in pages {
        let whole: Vec<(&[u8], Object)> = [&b"Resources"[..], b"MediaBox", b"CropBox", b"Rotate"].into_iter().filter_map(|k| inherited(&src, *id, k).map(|v| (k, v))).collect();
        let p = src.get_dictionary_mut(*id)?;
        for (k, v) in whole {
            p.set(k, v);
        }
        p.set("Parent", root);
        for k in [&b"StructParents"[..], b"B", b"Tabs"] {
            p.remove(k);
        }
    }
    let shift = out.max_id;
    let wanted = reachable(&src, pages, root);
    let map: BTreeMap<ObjectId, ObjectId> = wanted.iter().enumerate().map(|(i, id)| (*id, (shift + 1 + i as u32, 0))).collect();
    for id in &wanted {
        let Ok(o) = src.get_object(*id) else { continue };
        let mut o = o.clone();
        relink(&mut o, &map, root);
        out.objects.insert(map[id], o);
    }
    out.max_id = shift + wanted.len() as u32;
    Ok(pages.iter().filter_map(|p| map.get(p).copied()).collect())
}

/// Everything the pages need, without wandering to other pages through their parents.
fn reachable(d: &Document, pages: &[ObjectId], root: ObjectId) -> Vec<ObjectId> {
    fn refs(o: &Object, out: &mut Vec<ObjectId>) {
        match o {
            Object::Reference(r) => out.push(*r),
            Object::Array(a) => a.iter().for_each(|o| refs(o, out)),
            Object::Dictionary(x) => x.iter().for_each(|(_, o)| refs(o, out)),
            Object::Stream(s) => s.dict.iter().for_each(|(_, o)| refs(o, out)),
            _ => {}
        }
    }
    let is_page = |id: ObjectId| d.get_dictionary(id).ok().and_then(|x| x.get(b"Type").ok()).and_then(|t| t.as_name().ok()).is_some_and(|t| t == b"Page" || t == b"Pages");
    let mut seen: std::collections::BTreeSet<ObjectId> = pages.iter().copied().collect();
    let mut todo: Vec<ObjectId> = pages.to_vec();
    while let Some(id) = todo.pop() {
        let Ok(o) = d.get_object(id) else { continue };
        let mut r = Vec::new();
        refs(o, &mut r);
        for x in r {
            if x != root && !seen.contains(&x) && !is_page(x) {
                seen.insert(x);
                todo.push(x);
            }
        }
    }
    seen.into_iter().collect()
}

fn relink(o: &mut Object, map: &BTreeMap<ObjectId, ObjectId>, root: ObjectId) {
    match o {
        Object::Reference(r) if *r == root => {}
        Object::Reference(r) => match map.get(r) {
            Some(n) => *r = *n,
            None => *o = Object::Null,
        },
        Object::Array(a) => a.iter_mut().for_each(|x| relink(x, map, root)),
        Object::Dictionary(d) => d.iter_mut().for_each(|(_, x)| relink(x, map, root)),
        Object::Stream(s) => s.dict.iter_mut().for_each(|(_, x)| relink(x, map, root)),
        _ => {}
    }
}

fn finish(out: &mut Document, root: ObjectId, pages: Vec<ObjectId>) {
    out.objects.insert(root, dictionary! { "Type" => "Pages", "Count" => pages.len() as i64, "Kids" => pages.into_iter().map(Object::Reference).collect::<Vec<_>>() }.into());
    let info = out.add_object(dictionary! { "Producer" => Object::string_literal("Filewren") });
    let cat = out.add_object(dictionary! { "Type" => "Catalog", "Pages" => root });
    out.trailer.set("Root", cat);
    out.trailer.set("Info", info);
}

/// Some pages of a PDF as a new one. Page numbers count from 0.
pub fn extract(bytes: &[u8], password: Option<&str>, pages: &[usize]) -> Res<Vec<u8>> {
    let d = load(bytes, password)?;
    let all: Vec<ObjectId> = d.get_pages().into_values().collect();
    let ids: Vec<ObjectId> = pages.iter().filter_map(|p| all.get(*p).copied()).collect();
    if ids.len() != pages.len() || ids.is_empty() {
        return Err(AppError::damaged("page out of range"));
    }
    let mut out = Document::with_version("1.7");
    let root = out.new_object_id();
    let ids = append(&mut out, root, d, &ids)?;
    finish(&mut out, root, ids);
    save(out)
}

pub struct Sheet {
    pub jpeg: Vec<u8>,
    pub w: u32,
    pub h: u32,
    pub dpi: f32,
    pub words: Vec<Word>,
}

/// Pictures as a PDF, one page each, with their text laid over them.
pub fn from_pictures(sheets: Vec<Sheet>) -> Res<Vec<u8>> {
    let mut d = Document::with_version("1.7");
    let root = d.new_object_id();
    let font = ghost_font(&mut d);
    let mut ids = Vec::new();
    for s in sheets {
        let (w, h) = (s.w as f32 * 72.0 / s.dpi, s.h as f32 * 72.0 / s.dpi);
        let mut img = Stream::new(dictionary! { "Type" => "XObject", "Subtype" => "Image", "Width" => i64::from(s.w), "Height" => i64::from(s.h), "ColorSpace" => "DeviceRGB", "BitsPerComponent" => 8, "Filter" => "DCTDecode" }, s.jpeg);
        img.allows_compression = false;
        let img = d.add_object(img);
        let c = d.add_object(Stream::new(dictionary! {}, format!("q {w:.3} 0 0 {h:.3} 0 0 cm /Scan Do Q\n{}", if s.words.is_empty() { String::new() } else { ghost_text(&s.words, w, h) }).into_bytes()));
        ids.push(d.add_object(dictionary! { "Type" => "Page", "Parent" => root, "MediaBox" => vec![0.into(), 0.into(), Object::Real(f64::from(w)), Object::Real(f64::from(h))], "Contents" => c, "Resources" => dictionary! { "XObject" => dictionary! { "Scan" => img }, "Font" => dictionary! { "FwGhost" => font } } }));
    }
    finish(&mut d, root, ids);
    save(d)
}

// ---- Pages Filewren sets itself ----

struct Face {
    id: ObjectId,
    data: &'static [u8],
}

fn face(d: &mut Document, name: &str, data: &'static [u8]) -> Res<Face> {
    let f = ttf_parser::Face::parse(data, 0).map_err(AppError::internal)?;
    let k = 1000.0 / f32::from(f.units_per_em());
    let widths: Vec<Object> = (0..f.number_of_glyphs()).map(|g| Object::Integer((f32::from(f.glyph_hor_advance(ttf_parser::GlyphId(g)).unwrap_or(0)) * k) as i64)).collect();
    let mut map: BTreeMap<u16, char> = BTreeMap::new();
    for t in f.tables().cmap.iter().flat_map(|c| c.subtables) {
        if t.is_unicode() {
            t.codepoints(|c| {
                if let (Some(ch), Some(g)) = (char::from_u32(c), t.glyph_index(c)) {
                    map.entry(g.0).or_insert(ch);
                }
            });
        }
    }
    let mut cm = String::from("/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n/CMapName /Adobe-Identity-UCS def\n/CMapType 2 def\n1 begincodespacerange\n<0000> <FFFF>\nendcodespacerange\n");
    let all: Vec<_> = map.into_iter().collect();
    for part in all.chunks(100) {
        cm.push_str(&format!("{} beginbfchar\n", part.len()));
        for (g, c) in part {
            let mut b = [0u16; 2];
            let u: String = c.encode_utf16(&mut b).iter().map(|u| format!("{u:04X}")).collect();
            cm.push_str(&format!("<{g:04X}> <{u}>\n"));
        }
        cm.push_str("endbfchar\n");
    }
    cm.push_str("endcmap\nend\nend");
    let cmap = d.add_object(Stream::new(dictionary! {}, cm.into_bytes()));
    let file = d.add_object(Stream::new(dictionary! { "Length1" => data.len() as i64 }, data.to_vec()));
    let b = f.global_bounding_box();
    let px = |v: i16| Object::Integer((f32::from(v) * k) as i64);
    let desc = d.add_object(dictionary! { "Type" => "FontDescriptor", "FontName" => name, "Flags" => 32, "FontBBox" => vec![px(b.x_min), px(b.y_min), px(b.x_max), px(b.y_max)], "ItalicAngle" => 0, "Ascent" => px(f.ascender()), "Descent" => px(f.descender()), "CapHeight" => 700, "StemV" => 80, "FontFile2" => file });
    let cid = d.add_object(dictionary! { "Type" => "Font", "Subtype" => "CIDFontType2", "BaseFont" => name, "CIDToGIDMap" => "Identity", "W" => vec![0.into(), Object::Array(widths)], "FontDescriptor" => desc, "CIDSystemInfo" => dictionary! { "Registry" => Object::string_literal("Adobe"), "Ordering" => Object::string_literal("Identity"), "Supplement" => 0 } });
    let id = d.add_object(dictionary! { "Type" => "Font", "Subtype" => "Type0", "BaseFont" => name, "Encoding" => "Identity-H", "DescendantFonts" => vec![cid.into()], "ToUnicode" => cmap });
    Ok(Face { id, data })
}

struct Setter {
    faces: Vec<Face>,
    out: String,
}

impl Setter {
    fn width(&self, f: usize, size: f32, s: &str) -> f32 {
        let Ok(t) = ttf_parser::Face::parse(self.faces[f].data, 0) else { return 0.0 };
        s.chars().filter_map(|c| t.glyph_index(c).and_then(|g| t.glyph_hor_advance(g))).map(f32::from).sum::<f32>() * size / f32::from(t.units_per_em())
    }
    fn fit(&self, f: usize, size: f32, s: &str, max: f32) -> String {
        if self.width(f, size, s) <= max {
            return s.to_string();
        }
        let mut c: Vec<char> = s.chars().collect();
        while c.len() > 1 && self.width(f, size, &(c.iter().collect::<String>() + "…")) > max {
            c.pop();
        }
        c.into_iter().collect::<String>().trim_end().to_string() + "…"
    }
    fn text(&mut self, f: usize, size: f32, x: f32, y: f32, grey: f32, s: &str) {
        let Ok(t) = ttf_parser::Face::parse(self.faces[f].data, 0) else { return };
        let hex: String = s.chars().filter_map(|c| t.glyph_index(c).or(t.glyph_index('?'))).map(|g| format!("{:04X}", g.0)).collect();
        self.out.push_str(&format!("BT {grey:.2} g /F{f} {size} Tf {x:.2} {y:.2} Td <{hex}> Tj ET\n"));
    }
    fn right(&mut self, f: usize, size: f32, x: f32, y: f32, grey: f32, s: &str) {
        let w = self.width(f, size, s);
        self.text(f, size, x - w, y, grey, s);
    }
    fn rule(&mut self, x0: f32, x1: f32, y: f32, grey: f32) {
        self.out.push_str(&format!("{grey:.2} G 0.6 w {x0:.2} {y:.2} m {x1:.2} {y:.2} l S\n"));
    }
}

fn setter(d: &mut Document) -> Res<Setter> {
    Ok(Setter { faces: vec![face(d, "Mulish-Regular", REGULAR)?, face(d, "Mulish-Bold", BOLD)?, face(d, "CourierPrime", TYPED)?], out: String::new() })
}

fn add_set_page(d: &mut Document, root: ObjectId, s: &mut Setter) -> ObjectId {
    let c = d.add_object(Stream::new(dictionary! {}, std::mem::take(&mut s.out).into_bytes()));
    let mut fonts = Dictionary::new();
    for (i, f) in s.faces.iter().enumerate() {
        fonts.set(format!("F{i}"), f.id);
    }
    d.add_object(dictionary! { "Type" => "Page", "Parent" => root, "MediaBox" => vec![0.into(), 0.into(), Object::Real(f64::from(A4.0)), Object::Real(f64::from(A4.1))], "Contents" => c, "Resources" => dictionary! { "Font" => fonts } })
}

const A4: (f32, f32) = (595.28, 841.89);

pub struct Part {
    pub date: String,
    pub name: String,
    pub amount: String,
    pub pdf: Vec<u8>,
    pub password: Option<String>,
}

pub struct Cover {
    pub title: String,
    pub note: String,
    pub made: String,
    /// One line per currency.
    pub totals: Vec<String>,
}

fn unicode(s: &str) -> Object {
    let mut v = vec![0xFE, 0xFF];
    v.extend(s.encode_utf16().flat_map(u16::to_be_bytes));
    Object::String(v, StringFormat::Hexadecimal)
}

/// Several documents as one PDF: a list with page numbers, a bookmark per document and running page numbers.
pub fn bundle(cover: &Cover, parts: Vec<Part>, mut step: impl FnMut(usize) -> Res<()>) -> Res<Vec<u8>> {
    let mut out = Document::with_version("1.7");
    let root = out.new_object_id();
    let mut s = setter(&mut out)?;
    let mut pages: Vec<ObjectId> = Vec::new();
    let mut rows: Vec<(String, String, String, ObjectId, usize)> = Vec::new();
    for (i, p) in parts.into_iter().enumerate() {
        step(i)?;
        let src = load(&p.pdf, p.password.as_deref())?;
        let all: Vec<ObjectId> = src.get_pages().into_values().collect();
        let ids = append(&mut out, root, src, &all)?;
        let Some(first) = ids.first() else { continue };
        rows.push((p.date, p.name, p.amount, *first, pages.len()));
        pages.extend(ids);
    }
    if rows.is_empty() {
        return Err(AppError::new("empty_bundle", "This bundle has no documents.", "Add documents to it first."));
    }
    const FIRST: usize = 26;
    const MORE: usize = 34;
    let sheets = 1 + rows.len().saturating_sub(FIRST).div_ceil(MORE);
    let total = sheets + pages.len();
    let (l, r) = (56.0, A4.0 - 56.0);
    let mut front = Vec::new();
    let mut at = 0;
    for n in 0..sheets {
        let mut y = if n == 0 {
            let t = s.fit(1, 24.0, &cover.title, r - l);
            s.text(1, 24.0, l, 760.0, 0.1, &t);
            let line = format!("{} document{}, {} pages. Made on {}.", rows.len(), if rows.len() == 1 { "" } else { "s" }, total, cover.made);
            s.text(0, 10.5, l, 740.0, 0.35, &line);
            let note = s.fit(0, 10.5, &cover.note, r - l);
            s.text(0, 10.5, l, 725.0, 0.35, &note);
            692.0
        } else {
            784.0
        };
        let mut links: Vec<Object> = Vec::new();
        for (date, name, amount, target, start) in rows.iter().skip(at).take(if n == 0 { FIRST } else { MORE }) {
            s.rule(l, r, y + 14.0, 0.82);
            s.text(2, 10.0, l, y, 0.15, date);
            let name = s.fit(0, 10.5, name, 270.0);
            s.text(0, 10.5, l + 76.0, y, 0.1, &name);
            s.right(2, 10.0, r - 44.0, y, 0.15, amount);
            s.right(0, 10.5, r, y, 0.1, &(sheets + start + 1).to_string());
            links.push(out.add_object(dictionary! { "Type" => "Annot", "Subtype" => "Link", "Rect" => vec![Object::Real(f64::from(l)), Object::Real(f64::from(y - 5.0)), Object::Real(f64::from(r)), Object::Real(f64::from(y + 13.0))], "Border" => vec![0.into(), 0.into(), 0.into()], "Dest" => vec![(*target).into(), "Fit".into()] }).into());
            y -= 21.0;
            at += 1;
        }
        s.rule(l, r, y + 14.0, 0.82);
        if n + 1 == sheets {
            for t in &cover.totals {
                y -= 4.0;
                s.text(1, 10.5, l + 76.0, y, 0.1, "Sum of amounts");
                s.right(2, 10.0, r - 44.0, y, 0.1, t);
                y -= 15.0;
            }
        }
        let id = add_set_page(&mut out, root, &mut s);
        out.get_dictionary_mut(id)?.set("Annots", links);
        front.push(id);
    }
    // Page numbers in the bottom margin, small enough to stay clear of the letter.
    let font = s.faces[0].id;
    for (i, id) in pages.iter().enumerate() {
        let b = bounds(&out, *id);
        let turn = inherited(&out, *id, b"Rotate").and_then(|o| num(&o)).unwrap_or(0.0) as i32;
        let (w, h) = if turn.rem_euclid(180) == 90 { (b[3] - b[1], b[2] - b[0]) } else { (b[2] - b[0], b[3] - b[1]) };
        // From the upright page back into the page's own space.
        let m: M = match turn.rem_euclid(360) {
            90 => [0.0, 1.0, -1.0, 0.0, b[0] + h, b[1]],
            180 => [-1.0, 0.0, 0.0, -1.0, b[0] + w, b[1] + h],
            270 => [0.0, -1.0, 1.0, 0.0, b[0], b[1] + w],
            _ => [1.0, 0.0, 0.0, 1.0, b[0], b[1]],
        };
        s.right(0, 7.5, w - 14.0, 9.0, 0.35, &format!("{} / {}", sheets + i + 1, total));
        let stamp = std::mem::take(&mut s.out).replace("/F0 ", "/FwPage ");
        let open = out.add_object(Stream::new(dictionary! {}, b"q\n".to_vec()));
        let c = out.add_object(Stream::new(dictionary! {}, format!("\nQ q {} {} {} {} {:.3} {:.3} cm\n{stamp}Q\n", m[0], m[1], m[2], m[3], m[4], m[5]).into_bytes()));
        let mut contents = vec![Object::Reference(open)];
        contents.extend(out.get_page_contents(*id).into_iter().map(Object::Reference));
        contents.push(c.into());
        let mut res = match inherited(&out, *id, b"Resources") {
            Some(Object::Dictionary(r)) => r,
            _ => Dictionary::new(),
        };
        let mut fonts = match res.get(b"Font").ok().and_then(|f| out.dereference(f).ok()).map(|x| x.1.clone()) {
            Some(Object::Dictionary(f)) => f,
            _ => Dictionary::new(),
        };
        fonts.set("FwPage", font);
        res.set("Font", fonts);
        let p = out.get_dictionary_mut(*id)?;
        p.set("Contents", contents);
        p.set("Resources", res);
    }
    let marks: Vec<(String, ObjectId)> = std::iter::once(("Contents".to_string(), front[0])).chain(rows.iter().map(|r| (format!("{} {}", r.0, r.1).trim().to_string(), r.3))).collect();
    front.extend(pages);
    finish(&mut out, root, front);
    outline(&mut out, &marks)?;
    save(out)
}

fn outline(d: &mut Document, marks: &[(String, ObjectId)]) -> Res<()> {
    let root = d.new_object_id();
    let ids: Vec<ObjectId> = marks.iter().map(|_| d.new_object_id()).collect();
    for (i, (t, page)) in marks.iter().enumerate() {
        let mut o = dictionary! { "Title" => unicode(t), "Parent" => root, "Dest" => vec![(*page).into(), "Fit".into()] };
        if i > 0 {
            o.set("Prev", ids[i - 1]);
        }
        if let Some(n) = ids.get(i + 1) {
            o.set("Next", *n);
        }
        d.objects.insert(ids[i], o.into());
    }
    d.objects.insert(root, dictionary! { "Type" => "Outlines", "Count" => ids.len() as i64, "First" => ids[0], "Last" => ids[ids.len() - 1] }.into());
    let cat = d.trailer.get(b"Root")?.as_reference()?;
    let cat = d.get_dictionary_mut(cat)?;
    cat.set("Outlines", root);
    cat.set("PageMode", "UseOutlines");
    Ok(())
}

/// Sheets to print and lay between documents before scanning a stack.
pub fn separators(count: usize) -> Res<Vec<u8>> {
    let code = qrcode::QrCode::new(SEPARATOR).map_err(AppError::internal)?;
    let (n, c) = (code.width(), code.to_colors());
    let mut d = Document::with_version("1.7");
    let root = d.new_object_id();
    let mut s = setter(&mut d)?;
    let mut ids = Vec::new();
    for _ in 0..count.clamp(1, 50) {
        let cell = 9.0;
        let (x0, y0) = ((A4.0 - n as f32 * cell) / 2.0, 360.0);
        s.out.push_str("0 g\n");
        for (i, _) in c.iter().enumerate().filter(|(_, c)| **c == qrcode::Color::Dark) {
            // A hair larger, so no viewer leaves white seams between squares.
            s.out.push_str(&format!("{:.2} {:.2} {:.2} {:.2} re\n", x0 + (i % n) as f32 * cell, y0 + (n - 1 - i / n) as f32 * cell, cell + 0.1, cell + 0.1));
        }
        s.out.push_str("f\n");
        for (f, size, y, t) in [(1, 26.0, 690.0, "New document starts after this sheet"), (0, 13.0, 300.0, "Lay one of these between documents, scan the whole stack at once,"), (0, 13.0, 282.0, "and Filewren splits it here. The sheet itself is left out."), (0, 13.0, 264.0, "It can be used again and works any way up.")] {
            let w = s.width(f, size, t);
            s.text(f, size, (A4.0 - w) / 2.0, y, 0.1, t);
        }
        ids.push(add_set_page(&mut d, root, &mut s));
    }
    finish(&mut d, root, ids);
    save(d)
}

/// A plain letter: ragged right, blank lines kept, as many pages as it takes.
pub fn letter(text: &str) -> Res<Vec<u8>> {
    let mut d = Document::with_version("1.7");
    let root = d.new_object_id();
    let mut s = setter(&mut d)?;
    let (l, r, size, step) = (71.0, A4.0 - 71.0, 11.0, 15.5);
    let mut lines: Vec<String> = Vec::new();
    for p in text.replace('\r', "").replace('\t', "    ").split('\n') {
        let mut line = String::new();
        for w in p.split(' ') {
            let longer = if line.is_empty() { w.to_string() } else { format!("{line} {w}") };
            if !line.is_empty() && s.width(0, size, &longer) > r - l {
                lines.push(std::mem::replace(&mut line, w.to_string()));
            } else {
                line = longer;
            }
        }
        lines.push(s.fit(0, size, &line, r - l));
    }
    let mut ids = Vec::new();
    for sheet in lines.chunks(44) {
        for (i, t) in sheet.iter().enumerate() {
            s.text(0, size, l, 770.0 - i as f32 * step, 0.08, t);
        }
        ids.push(add_set_page(&mut d, root, &mut s));
    }
    finish(&mut d, root, ids);
    save(d)
}

/// How many pages, without drawing any.
pub fn count(bytes: &[u8]) -> Res<usize> {
    Ok(load(bytes, None)?.get_pages().len())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(t: &str, x: f32, y: f32) -> Word {
        Word { text: t.into(), x, y, w: 0.1, h: 0.02, conf: 90, line: 0 }
    }

    #[test]
    fn placing_turns_corners_to_the_right_spot() {
        let at = |m: M, x: f32, y: f32| (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5]);
        let b = [10.0, 20.0, 110.0, 220.0];
        // Turned a quarter clockwise, the top left corner ends up top right.
        let (m, w, h) = placing(b, 90, 0.0);
        assert_eq!((w, h), (200.0, 100.0));
        assert_eq!(at(m, 10.0, 220.0), (200.0, 100.0));
        assert_eq!(at(placing(b, 180, 0.0).0, 10.0, 220.0), (100.0, 0.0));
        assert_eq!(at(placing(b, 270, 0.0).0, 10.0, 220.0), (0.0, 0.0));
        // Text that runs downhill to the right is lifted on the right.
        let (m, ..) = placing(b, 0, 5.0);
        assert!(at(m, 110.0, 120.0).1 > 100.0 && at(m, 10.0, 120.0).1 < 100.0);
    }

    #[test]
    fn a_letter_runs_on_to_the_next_page() {
        assert_eq!(count(&letter("Dear Sir or Madam,\n\nplease send it.").unwrap()).unwrap(), 1);
        assert_eq!(count(&letter(&"A line of a letter that goes on for quite a while, so that it has to be broken somewhere near its end.\n".repeat(30)).unwrap()).unwrap(), 2);
    }

    #[test]
    fn split_copy_and_bundle_keep_page_counts() {
        let five = separators(5).unwrap();
        assert_eq!(count(&five).unwrap(), 5);
        assert_eq!(count(&extract(&five, None, &[1, 3]).unwrap()).unwrap(), 2);
        assert!(extract(&five, None, &[9]).is_err());
        let sides: Vec<Side> = (0..5).map(|i| Side { rotation: 90 * i, skew: if i == 1 { 2.0 } else { 0.0 }, hidden: i == 4, words: vec![w("Łódź", 0.1, 0.1), w("bill", 0.3, 0.1)] }).collect();
        let s = searchable(&five, None, &sides).unwrap();
        assert_eq!(count(&s).unwrap(), 4);
        assert!(searchable(&five, None, &vec![Side { hidden: true, ..Default::default() }; 5]).is_err());
        let parts = (0..40).map(|i| Part { date: "2026-03-14".into(), name: format!("Document {i} with a rather long name that has to be shortened to fit the line"), amount: "£84.20".into(), pdf: s.clone(), password: None }).collect();
        let b = bundle(&Cover { title: "Tax 2026".into(), note: String::new(), made: "2026-12-24".into(), totals: vec!["£3,368.00".into()] }, parts, |_| Ok(())).unwrap();
        assert_eq!(count(&b).unwrap(), 2 + 160);
    }
}
