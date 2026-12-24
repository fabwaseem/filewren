// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum
pub mod app;
pub mod commands;
pub mod core;
pub mod db;
pub mod engine;
pub mod error;
pub mod pages;
pub mod platform;

use crate::app::App;
use crate::engine::reader::Hub;
use crate::engine::render::{PDFIUM, Renderer};
use std::path::PathBuf;
use std::sync::Arc;
use tauri::{Emitter, Manager};

/// Says that the computer started the program, not a person.
pub const BACKGROUND: &str = "--in-background";

/// The maker's site and the source code. Together with the sources of retention hints, the only addresses it opens.
pub const LINKS: [&str; 2] = ["https://fabwaseem.com/", "https://github.com/fabwaseem/filewren"];

fn start_log(dir: &std::path::Path) {
    let filter = |m: &tracing::Metadata| *m.level() <= tracing::Level::INFO && m.target().starts_with("filewren");
    use tracing_subscriber::prelude::*;
    if cfg!(debug_assertions) {
        let _ = tracing_subscriber::registry().with(tracing_subscriber::fmt::layer().with_writer(std::io::stderr).with_filter(tracing_subscriber::filter::filter_fn(filter))).try_init();
        return;
    }
    // Errors only by number and file kind; names and contents of documents are never written here.
    let path = dir.join("filewren.log");
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > 1 << 20) {
        let _ = std::fs::rename(&path, dir.join("filewren.old.log"));
    }
    if let Ok(f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = tracing_subscriber::registry().with(tracing_subscriber::fmt::layer().with_ansi(false).with_writer(std::sync::Mutex::new(f)).with_filter(tracing_subscriber::filter::filter_fn(filter))).try_init();
    }
}

/// Files that come with the program. In development they are still in the source folder.
pub(crate) fn resource(app: &tauri::AppHandle, name: &str, dev: &str) -> PathBuf {
    let p = app.path().resource_dir().unwrap_or_default().join(name);
    // Tesseract opens files the old way and does not understand the long form of a path that starts with \\?\ .
    let p = p.to_str().and_then(|s| s.strip_prefix(r"\\?\")).filter(|s| s.as_bytes().get(1) == Some(&b':')).map(PathBuf::from).unwrap_or(p);
    if cfg!(debug_assertions) && !p.exists() { PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(dev) } else { p }
}

fn show(app: &tauri::AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

/// The wren in the notification area: the way back to a closed window, and the way out.
fn tray(app: &tauri::AppHandle) -> tauri::Result<()> {
    use tauri::menu::{Menu, MenuItem};
    use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
    let open = MenuItem::with_id(app, "open", "Open Filewren", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let mut t = TrayIconBuilder::with_id("wren").tooltip("Filewren").menu(&Menu::with_items(app, &[&open, &quit])?).show_menu_on_left_click(false);
    if let Some(i) = app.default_window_icon() {
        t = t.icon(i.clone());
    }
    t.on_menu_event(|app, e| if e.id() == "quit" { app.exit(0) } else { show(app) })
        .on_tray_icon_event(|t, e| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
                show(t.app_handle());
            }
        })
        .build(app)?;
    Ok(())
}

pub fn run() {
    let result = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            show(app);
        }))
        .plugin(tauri_plugin_window_state::Builder::default().with_state_flags(tauri_plugin_window_state::StateFlags::all() & !tauri_plugin_window_state::StateFlags::VISIBLE & !tauri_plugin_window_state::StateFlags::DECORATIONS).build())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_autostart::init(tauri_plugin_autostart::MacosLauncher::LaunchAgent, Some(vec![BACKGROUND])))
        .on_window_event(|w, e| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = e
                && w.app_handle().try_state::<Arc<App>>().is_some_and(|s| s.prefs().background)
            {
                api.prevent_close();
                let _ = w.hide();
            }
        })
        .register_asynchronous_uri_scheme_protocol("page", |cx, req, done| {
            let app = cx.app_handle().clone();
            let path = req.uri().path().to_string();
            tauri::async_runtime::spawn_blocking(move || {
                let r = app.try_state::<Arc<App>>().map(|s| pages::picture(&s, &path));
                let b = tauri::http::Response::builder().header("Cache-Control", "no-store");
                let _ = match r {
                    Some(Ok(v)) => b.header("Content-Type", "image/jpeg").body(v.to_vec()),
                    Some(Err(e)) => b.status(if e.code == "missing" { 404 } else { 422 }).body(e.message.into_bytes()),
                    None => b.status(503).body(vec![]),
                }
                .map(|r| done.respond(r));
            });
        })
        .setup(|app| {
            // Another place for the program's own data, for tests and for carrying it on a stick.
            let dir = match std::env::var_os("FILEWREN_DATA_DIR").filter(|d| !d.is_empty()).map(PathBuf::from) {
                Some(d) => d,
                None => app.path().app_local_data_dir()?,
            };
            std::fs::create_dir_all(&dir)?;
            start_log(&dir);
            let h = app.handle().clone();
            let renderer = Renderer::start(resource(app.handle(), PDFIUM, &format!("resources/pdfium/{PDFIUM}")));
            let hub = Arc::new(Hub::new(renderer, resource(app.handle(), "tessdata", "resources/tessdata"), Box::new(move |n, v| { let _ = h.emit(n, v); })));
            let state = Arc::new(App::new(app.handle().clone(), dir, hub.clone()));
            if let Some(p) = state.prefs().archive {
                // A missing drive must not stop the program: the interface explains it.
                if std::path::Path::new(&p).exists() && let Err(e) = state.open(std::path::Path::new(&p)) {
                    tracing::error!(%e, "opening the archive");
                }
            }
            app::start_readers(&hub);
            app::keep_house(state.clone());
            app.manage(state);
            tray(app.handle())?;
            if let Some(w) = app.get_webview_window("main") {
                platform::snap_button(&w);
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::app_overview,
            commands::theme_set,
            commands::notify_set,
            commands::background_set,
            commands::setting_set,
            commands::archive_open,
            commands::sample_open,
            commands::archive_close,
            commands::counts,
            commands::reading_pause,
            commands::focus_doc,
            commands::job_stop,
            commands::drawers,
            commands::drawer_add,
            commands::drawer_rename,
            commands::drawer_sort,
            commands::drawer_remove,
            commands::drawer_reveal,
            commands::drawer_lock_new,
            commands::drawer_unlock,
            commands::drawer_relock,
            commands::drawer_passphrase,
            commands::drawer_lock_remove,
            commands::add_files,
            commands::scanners,
            commands::scan,
            commands::separators_save,
            commands::watched,
            commands::watch_count,
            commands::watch_add,
            commands::watch_set,
            commands::watch_remove,
            commands::search,
            commands::rows,
            commands::detail,
            commands::marks,
            commands::page_words,
            commands::known,
            commands::searches,
            commands::search_save,
            commands::search_delete,
            commands::file_doc,
            commands::file_unchecked,
            commands::move_docs,
            commands::tag_docs,
            commands::discard,
            commands::restore,
            commands::purge,
            commands::undo,
            commands::undo_label,
            commands::page_turn,
            commands::page_level,
            commands::page_show,
            commands::read_again,
            commands::password_set,
            commands::split,
            commands::unsplit,
            commands::open_doc,
            commands::reveal_doc,
            commands::reveal_keep,
            commands::reveal_archive,
            commands::licence_open,
            commands::link_open,
            commands::save_copy,
            commands::save_copies,
            commands::list_save,
            commands::reminders,
            commands::reminder_done,
            commands::reminder_move,
            commands::calendar_save,
            commands::lookout,
            commands::finding_mind,
            commands::bank_lines,
            commands::bank_mark,
            commands::letter_draft,
            commands::letter_save,
            commands::trust_sender,
            commands::rules,
            commands::rule_save,
            commands::rule_switch,
            commands::rule_delete,
            commands::bundles,
            commands::bundle_save,
            commands::bundle_delete,
            commands::bundle_set,
            commands::bundle_write,
            commands::verify,
            commands::adopt,
            commands::export_all,
        ])
        .build(tauri::generate_context!());
    match result {
        Ok(app) => app.run(|_app, _event| {
            // A click on the Dock icon brings a closed window back.
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Reopen { .. } = _event {
                show(_app);
            }
        }),
        Err(e) => {
            tracing::error!(%e, "startup");
            std::process::exit(1);
        }
    }
}
