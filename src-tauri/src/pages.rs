// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum
//! Page pictures for the interface: `page://localhost/<doc>/<page>/<width>/<rev>[/original]`. They are
//! made on demand and kept in memory only, so nothing from a locked drawer ends up on disk.
use crate::app::App;
use crate::engine::reader::key;
use crate::engine::render::Lane;
use crate::error::{AppError, Res};
use std::sync::{Arc, Mutex};

const ROOM: usize = 96 << 20;

type Key = (u64, usize, u32, i64, bool);
/// The pictures, newest last, and how many bytes they take together.
type Kept = (Vec<(Key, Arc<Vec<u8>>)>, usize);
static CACHE: Mutex<Kept> = Mutex::new((Vec::new(), 0));

pub fn forget() {
    *CACHE.lock().unwrap_or_else(|e| e.into_inner()) = (Vec::new(), 0);
}

pub fn picture(app: &App, path: &str) -> Res<Arc<Vec<u8>>> {
    let p: Vec<&str> = path.trim_matches('/').split('/').collect();
    let bad = || AppError::internal("page address");
    let (id, n, width, rev): (i64, usize, u32, i64) = (p.first().and_then(|x| x.parse().ok()).ok_or_else(bad)?, p.get(1).and_then(|x| x.parse().ok()).ok_or_else(bad)?, p.get(2).and_then(|x| x.parse().ok()).ok_or_else(bad)?, p.get(3).and_then(|x| x.parse().ok()).ok_or_else(bad)?);
    let original = p.get(4) == Some(&"original");
    let width = width.clamp(60, 3200);
    let a = app.hub.archive()?;
    let k = key(&a, id);
    let ck = (k, n, width, rev, original);
    // A relocked drawer must not answer from memory.
    let info = a.page_state(id, n as i64)?;
    if info.is_none() {
        a.open_for_view(id)?;
    }
    if let Ok(mut g) = CACHE.lock()
        && let Some(i) = g.0.iter().position(|e| e.0 == ck)
    {
        let e = g.0.remove(i);
        let v = e.1.clone();
        g.0.push(e);
        return Ok(v);
    }
    let (turn, skew) = if original { (0, 0.0) } else { info.map_or((0, 0.0), |i| (i.rotation, i.skew)) };
    let a2 = a.clone();
    let pic = app.hub.renderer.with(Lane::View, k, move || a2.open_for_view(id), move |s| {
        let (w, h) = s.size(n)?;
        let wanted = if turn % 180 == 0 { width } else { (width as f32 * w / h.max(1.0)) as u32 };
        s.draw(n, wanted.max(40))
    })?;
    let v = Arc::new(pic.turned(turn).straightened(-skew).jpeg(if width < 400 { 80 } else { 88 })?);
    if let Ok(mut g) = CACHE.lock() {
        g.1 += v.len();
        g.0.push((ck, v.clone()));
        while g.1 > ROOM && g.0.len() > 1 {
            let old = g.0.remove(0);
            g.1 -= old.1.len();
        }
    }
    Ok(v)
}
