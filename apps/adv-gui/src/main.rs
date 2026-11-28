//! `advent` — the egui desktop front end (crate `adv-gui`). See `GUIDE.md`.
//!
//! The project is the local one (`.adv/`) at or above the first argument (`advent C:/aoc`) or the
//! current directory, else the per-user configuration (see `adv_core::config`).

// Release builds are GUI-subsystem programs on Windows: no console window, and a shell that
// starts one returns at once. Debug builds keep the console for `eprintln!`.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use adv_app::{AppCore, AppOptions};
use adv_auth::CredentialStore;
use adv_gui::app::kind_registry;
use adv_gui::{AdvApp, AuthStatus};
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

fn main() -> anyhow::Result<()> {
    let cwd = std::env::current_dir()?;
    let arg = std::env::args_os().nth(1).map(PathBuf::from);
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_title("adv").with_inner_size([1400.0, 900.0]),
        persist_window: true,
        ..Default::default()
    };
    eframe::run_native(
        "adv",
        options,
        Box::new(move |cc| {
            // The waker runs on the engine thread; it reads the context set here.
            let ctx_cell: Arc<OnceLock<egui::Context>> = Arc::new(OnceLock::new());
            let _ = ctx_cell.set(cc.egui_ctx.clone());
            install_symbol_fallback(&cc.egui_ctx);
            let starter = Box::new(move |project| {
                let cell = ctx_cell.clone();
                let waker: Arc<dyn Fn() + Send + Sync> = Arc::new(move || {
                    if let Some(c) = cell.get() {
                        c.request_repaint();
                    }
                });
                AppCore::start(project, AppOptions { waker: Some(waker), kinds: Some(kind_registry()), offline: false })
            });
            let mut app = AdvApp::new(arg.unwrap_or(cwd), starter);
            if let Some(storage) = cc.storage {
                app.load_settings(storage);
            }
            // One quick look at the credential store (env / file / keyring) at startup.
            let status = match adv_auth::DefaultStore::default().load(adv_core::EventId::AOC) {
                Ok(Some(c)) => AuthStatus::TokenFound(format!("{:?}", c.source)),
                Ok(None) => AuthStatus::Required,
                Err(_) => AuthStatus::Unknown,
            };
            app.set_auth_status(status);
            Ok(Box::new(app))
        }),
    )
    .map_err(|e| anyhow::anyhow!("eframe: {e}"))
}

/// egui's bundled fonts lack many symbols the UI uses (★ ☆ ✔ …). Append a system symbol font, if
/// one is installed, as the last fallback of both families. Missing fonts are silently skipped.
fn install_symbol_fallback(ctx: &egui::Context) {
    const CANDIDATES: &[&str] = &[
        "C:/Windows/Fonts/seguisym.ttf",                     // Windows: Segoe UI Symbol
        "C:/Windows/Fonts/seguiemj.ttf",                     // Windows: Segoe UI Emoji
        "/System/Library/Fonts/Apple Symbols.ttf",           // macOS
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",   // Debian/Ubuntu
        "/usr/share/fonts/dejavu-sans-fonts/DejaVuSans.ttf", // Fedora
        "/usr/share/fonts/TTF/DejaVuSans.ttf",               // Arch
        "/usr/share/fonts/noto/NotoSansSymbols2-Regular.ttf",
    ];
    let mut fonts = egui::FontDefinitions::default();
    let mut added = false;
    for (i, path) in CANDIDATES.iter().enumerate() {
        if let Ok(bytes) = std::fs::read(path) {
            let name = format!("adv-symbols-{i}");
            fonts.font_data.insert(name.clone(), Arc::new(egui::FontData::from_owned(bytes)));
            for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
                fonts.families.entry(family).or_default().push(name.clone());
            }
            added = true;
        }
    }
    if added {
        ctx.set_fonts(fonts);
    }
}
