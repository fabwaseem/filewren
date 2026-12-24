// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum
//! Windows shows its snap layouts only over something that reports itself as a maximise button. A
//! nearly invisible child window lies over the drawn button, reports that, and passes clicks and
//! hover on. Layered child windows need the `supportedOS` entry in app.manifest.
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{TME_LEAVE, TME_NONCLIENT, TRACKMOUSEEVENT, TrackMouseEvent};
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::w;

/// The drawn button in CSS pixels: width, height, distance of its left edge from the right side.
const SIZE: (i32, i32, i32) = (46, 40, 92);

static TELL: OnceLock<Box<dyn Fn(bool) + Send + Sync>> = OnceLock::new();
static OVER: AtomicBool = AtomicBool::new(false);

fn over(on: bool) {
    if OVER.swap(on, Ordering::Relaxed) != on
        && let Some(f) = TELL.get()
    {
        f(on);
    }
}

/// Call on the thread that owns the window.
pub fn attach(parent: isize, tell: Box<dyn Fn(bool) + Send + Sync>) {
    if TELL.set(tell).is_err() {
        return;
    }
    let parent = HWND(parent as _);
    // SAFETY: ordinary window calls on a window of this process; both procedures live as long as the program.
    unsafe {
        let Ok(module) = GetModuleHandleW(None) else { return };
        let class = WNDCLASSW { lpfnWndProc: Some(button), hInstance: HINSTANCE(module.0), lpszClassName: w!("FilewrenMaximise"), ..Default::default() };
        RegisterClassW(&class);
        match CreateWindowExW(WS_EX_LAYERED | WS_EX_NOPARENTNOTIFY, w!("FilewrenMaximise"), w!(""), WS_CHILD | WS_VISIBLE | WS_CLIPSIBLINGS, 0, 0, 1, 1, Some(parent), None, Some(HINSTANCE(module.0)), None) {
            Ok(child) => {
                let _ = SetLayeredWindowAttributes(child, COLORREF(0), 1, LWA_ALPHA);
                place(parent, child);
                let _ = SetWindowSubclass(parent, Some(follow), 0x4657, child.0 as usize);
            }
            Err(e) => tracing::warn!(%e, "no snap layouts"),
        }
    }
}

unsafe fn place(parent: HWND, child: HWND) {
    let mut r = RECT::default();
    // SAFETY: both windows belong to this process.
    unsafe {
        if GetClientRect(parent, &mut r).is_ok() {
            let px = |v: i32| v * GetDpiForWindow(parent) as i32 / 96;
            let _ = SetWindowPos(child, Some(HWND_TOP), r.right - px(SIZE.2), 0, px(SIZE.0), px(SIZE.1), SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS);
        }
    }
}

unsafe extern "system" fn follow(parent: HWND, msg: u32, wp: WPARAM, lp: LPARAM, _: usize, child: usize) -> LRESULT {
    // SAFETY: called by Windows with valid arguments.
    unsafe {
        let r = DefSubclassProc(parent, msg, wp, lp);
        if msg == WM_SIZE || msg == WM_DPICHANGED {
            place(parent, HWND(child as _));
        }
        r
    }
}

unsafe extern "system" fn button(me: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // SAFETY: called by Windows with valid arguments.
    unsafe {
        match msg {
            WM_NCHITTEST => LRESULT(HTMAXBUTTON as isize),
            WM_NCMOUSEMOVE => {
                over(true);
                let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE | TME_NONCLIENT, hwndTrack: me, dwHoverTime: 0 };
                let _ = TrackMouseEvent(&mut t);
                DefWindowProcW(me, msg, wp, lp)
            }
            WM_NCMOUSELEAVE => {
                over(false);
                DefWindowProcW(me, msg, wp, lp)
            }
            // Swallowed, or Windows would draw its own old button.
            WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK => LRESULT(0),
            WM_NCLBUTTONUP => {
                if let Ok(p) = GetParent(me) {
                    let _ = ShowWindowAsync(p, if IsZoomed(p).as_bool() { SW_RESTORE } else { SW_MAXIMIZE });
                }
                LRESULT(0)
            }
            _ => DefWindowProcW(me, msg, wp, lp),
        }
    }
}
