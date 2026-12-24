// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum
//! Scanners through Windows Image Acquisition 2.0. Runs on its own thread, because scanners take their time.
use super::{ScanSettings, Scanner, ScannerInfo};
use crate::error::{AppError, Res};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use windows::Win32::Devices::ImageAcquisition::*;
use windows::Win32::Foundation::{HGLOBAL, S_FALSE};
use windows::Win32::System::Com::StructuredStorage::{CreateStreamOnHGlobal, PROPSPEC, PROPSPEC_0, PROPVARIANT, PRSPEC_PROPID, PropVariantToInt32, PropVariantToStringAlloc};
use windows::Win32::System::Com::{CLSCTX_LOCAL_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, IStream, STATFLAG_NONAME, STATSTG, STREAM_SEEK_SET};
use windows::core::{BSTR, HRESULT, Interface, Result, implement};

pub struct Wia;

pub fn explain(code: HRESULT) -> AppError {
    let (m, h) = match code {
        WIA_ERROR_PAPER_EMPTY => ("There is no paper in the feeder.", "Put the pages in, or choose the glass."),
        WIA_ERROR_PAPER_JAM => ("Paper is stuck in the scanner.", "Clear it, then scan the remaining pages. The pages scanned so far were kept."),
        WIA_ERROR_PAPER_PROBLEM | WIA_ERROR_MULTI_FEED => ("The scanner had trouble pulling in a page.", "Straighten the stack and try again. The pages scanned so far were kept."),
        WIA_ERROR_COVER_OPEN => ("The cover of the scanner is open.", "Close it and try again."),
        WIA_ERROR_OFFLINE | WIA_ERROR_DEVICE_COMMUNICATION => ("The scanner does not answer.", "Check that it is switched on and connected, then try again."),
        WIA_ERROR_BUSY | WIA_ERROR_DEVICE_LOCKED => ("The scanner is busy.", "Wait until it has finished, or close other scanning programs."),
        WIA_ERROR_WARMING_UP => ("The scanner is still warming up.", "Try again in a moment."),
        WIA_ERROR_USER_INTERVENTION => ("The scanner needs your attention.", "Look at its display, then try again."),
        _ => ("The scanner reported a problem.", "Try it with the program that came with it. You can also let that program save to a watched folder."),
    };
    tracing::warn!(code = format!("{:#x}", code.0), "scanner");
    AppError::new("scanner", m, h)
}

fn fail(e: windows::core::Error) -> AppError {
    explain(e.code())
}

fn spec(id: u32) -> PROPSPEC {
    PROPSPEC { ulKind: PRSPEC_PROPID, Anonymous: PROPSPEC_0 { propid: id } }
}

unsafe fn text(p: &IWiaPropertyStorage, id: u32) -> Result<String> {
    // SAFETY: one property into one value; the string is freed after copying.
    unsafe {
        let mut v = PROPVARIANT::default();
        p.ReadMultiple(1, &spec(id), &mut v)?;
        let s = PropVariantToStringAlloc(&v)?;
        let t = s.to_string().unwrap_or_default();
        CoTaskMemFree(Some(s.0 as _));
        Ok(t)
    }
}

unsafe fn number(p: &IWiaPropertyStorage, id: u32) -> Result<i32> {
    // SAFETY: as above.
    unsafe {
        let mut v = PROPVARIANT::default();
        p.ReadMultiple(1, &spec(id), &mut v)?;
        PropVariantToInt32(&v)
    }
}

unsafe fn set(p: &IWiaPropertyStorage, id: u32, v: i32) -> Result<()> {
    // SAFETY: one property from one value that outlives the call.
    unsafe { p.WriteMultiple(1, &spec(id), &PROPVARIANT::from(v), 2) }
}

/// Receives each page into memory.
#[implement(IWiaTransferCallback)]
struct Pages {
    streams: Arc<Mutex<Vec<IStream>>>,
    stop: Arc<AtomicBool>,
}

impl IWiaTransferCallback_Impl for Pages_Impl {
    fn TransferCallback(&self, _: i32, _: *const WiaTransferParams) -> Result<()> {
        // S_FALSE asks the scanner to stop.
        if self.stop.load(Ordering::Relaxed) { Err(S_FALSE.into()) } else { Ok(()) }
    }
    fn GetNextStream(&self, _: i32, _: &BSTR, _: &BSTR) -> Result<IStream> {
        // SAFETY: a new growable memory stream that frees itself.
        let s = unsafe { CreateStreamOnHGlobal(HGLOBAL::default(), true)? };
        if let Ok(mut g) = self.streams.lock() {
            g.push(s.clone());
        }
        Ok(s)
    }
}

fn bytes(s: &IStream) -> Result<Vec<u8>> {
    // SAFETY: the buffer is as long as the size we pass.
    unsafe {
        let mut st = STATSTG::default();
        s.Stat(&mut st, STATFLAG_NONAME)?;
        let mut v = vec![0u8; st.cbSize as usize];
        s.Seek(0, STREAM_SEEK_SET, None)?;
        let mut got = 0u32;
        s.Read(v.as_mut_ptr() as _, v.len() as u32, Some(&mut got)).ok()?;
        v.truncate(got as usize);
        Ok(v)
    }
}

/// Run with COM ready on a thread of its own.
fn with_com<T: Send + 'static>(f: impl FnOnce() -> Res<T> + Send + 'static) -> Res<T> {
    std::thread::spawn(move || {
        // SAFETY: balanced by CoUninitialize on the same thread.
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).ok().map_err(fail)?;
            let r = f();
            CoUninitialize();
            r
        }
    })
    .join()
    .unwrap_or_else(|_| Err(AppError::internal("scanner thread")))
}

fn manager() -> Res<IWiaDevMgr2> {
    // SAFETY: standard activation of a system component.
    unsafe { CoCreateInstance(&WiaDevMgr2, None, CLSCTX_LOCAL_SERVER) }.map_err(|e| {
        tracing::warn!(%e, "wia service");
        AppError::new("scanner", "The Windows scanner service is not running.", "Restart the computer, or let your scanner program save to a watched folder.")
    })
}

impl Scanner for Wia {
    fn list(&self) -> Res<Vec<ScannerInfo>> {
        with_com(|| {
            let m = manager()?;
            // SAFETY: plain enumeration; it reads what Windows knows and does not open a device.
            unsafe {
                let e = match m.EnumDeviceInfo(WIA_DEVINFO_ENUM_LOCAL as i32) {
                    Ok(e) => e,
                    Err(_) => return Ok(vec![]),
                };
                let mut out = Vec::new();
                loop {
                    let (mut p, mut n) = (None, 0u32);
                    if e.Next(1, &mut p, &mut n).is_err() || n == 0 {
                        break;
                    }
                    let Some(p) = p else { break };
                    // The high word says what kind of device it is; 1 is a scanner.
                    if number(&p, WIA_DIP_DEV_TYPE).map(|t| t >> 16) == Ok(1)
                        && let (Ok(id), Ok(name)) = (text(&p, WIA_DIP_DEV_ID), text(&p, WIA_DIP_DEV_NAME))
                    {
                        out.push(ScannerInfo { id, name });
                    }
                }
                Ok(out)
            }
        })
    }

    fn scan(&self, s: &ScanSettings, stop: &AtomicBool, page: &mut dyn FnMut(Vec<u8>)) -> Res<()> {
        let halt = Arc::new(AtomicBool::new(false));
        let (tx, rx) = std::sync::mpsc::channel::<Vec<u8>>();
        let (s, halt2) = (s.clone(), halt.clone());
        let work = std::thread::spawn(move || with_com(move || transfer(&s, halt2, tx)));
        loop {
            match rx.recv_timeout(std::time::Duration::from_millis(200)) {
                Ok(p) => page(p),
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => halt.store(stop.load(Ordering::Relaxed), Ordering::Relaxed),
                Err(_) => break,
            }
        }
        work.join().unwrap_or_else(|_| Err(AppError::internal("scanner thread")))?;
        if stop.load(Ordering::Relaxed) { Err(AppError::cancelled()) } else { Ok(()) }
    }
}

fn transfer(s: &ScanSettings, stop: Arc<AtomicBool>, tx: std::sync::mpsc::Sender<Vec<u8>>) -> Res<()> {
    let streams: Arc<Mutex<Vec<IStream>>> = Default::default();
    let m = manager()?;
    // SAFETY: WIA calls with values that live until they return, all on this thread.
    unsafe {
        let root = m.CreateDevice(0, &BSTR::from(s.scanner.as_str())).map_err(fail)?;
        let feeder = s.from != "glass";
        let want = if feeder { WIA_CATEGORY_FEEDER } else { WIA_CATEGORY_FLATBED };
        let kids = root.EnumChildItems(None).map_err(fail)?;
        let mut item: Option<IWiaItem2> = None;
        loop {
            let (mut x, mut n) = (None, 0u32);
            if kids.Next(1, &mut x, &mut n).is_err() || n == 0 {
                break;
            }
            if let Some(x) = x
                && x.GetItemCategory().is_ok_and(|c| c == want)
            {
                item = Some(x);
                break;
            }
        }
        let item = item.ok_or_else(|| if feeder { AppError::new("scanner", "This scanner has no document feeder.", "Choose the glass instead.") } else { AppError::new("scanner", "This scanner has no glass.", "Choose the feeder instead.") })?;
        let p: IWiaPropertyStorage = item.cast().map_err(fail)?;
        // The colour setting first: it can limit the sharpness on offer.
        let _ = set(&p, WIA_IPA_DATATYPE, if s.colour { WIA_DATA_COLOR } else { WIA_DATA_GRAYSCALE } as i32);
        let (_, _) = (set(&p, WIA_IPS_XRES, s.dpi as i32), set(&p, WIA_IPS_YRES, s.dpi as i32));
        if feeder {
            // 0 pages means all of them; 4 is both sides, 1 the front only.
            let _ = set(&p, WIA_IPS_PAGES, 0);
            let _ = set(&p, WIA_IPS_DOCUMENT_HANDLING_SELECT, if s.from == "both" { 4 } else { 1 });
        }
        let t: IWiaTransfer = item.cast().map_err(fail)?;
        let cb: IWiaTransferCallback = Pages { streams: streams.clone(), stop: stop.clone() }.into();
        let r = t.Download(0, &cb);
        for x in streams.lock().unwrap_or_else(|e| e.into_inner()).drain(..) {
            if let Ok(b) = bytes(&x)
                && b.len() > 100
            {
                let _ = tx.send(b);
            }
        }
        match r {
            // The feeder running empty after some pages is how a stack ends.
            Err(e) if e.code() == WIA_ERROR_PAPER_EMPTY && feeder => Ok(()),
            Err(_) if stop.load(Ordering::Relaxed) => Ok(()),
            Err(e) => Err(fail(e)),
            Ok(()) => Ok(()),
        }
    }
}
