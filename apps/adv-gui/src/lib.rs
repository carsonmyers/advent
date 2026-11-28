//! # adv-gui
//!
//! The egui desktop front end of adv (eframe 0.37 + egui_dock 0.22). [`AdvApp`] drives an
//! [`adv_app::AppCore`]: a left list (one year, one row per day), a dock with one tab per open
//! puzzle (description, samples, scene + timeline, log, run/submit), modals for submit, scaffold
//! and login, and toasts. See `GUIDE.md`.
//!
//! The UI entry point is [`AdvApp::show`], which takes the root `Ui` (eframe 0.37's `App::ui`
//! hands one over), so it can be driven headlessly with `egui::Context::run_ui` in tests.

pub mod app;
pub mod config_window;
pub mod doc;
pub mod leaderboard_window;
pub mod list;
pub mod logic;
pub mod modals;
pub mod os;
pub mod sample_rows;
pub mod tab;
pub mod toasts;

pub use app::{AdvApp, AuthStatus, CoreStarter};

use adv_app::Command;
use adv_core::PuzzleId;
use logic::{Badge, Tone};

/// Something the user asked for, collected while drawing and applied once per frame.
#[derive(Debug)]
pub enum Action {
    Send(Command),
    /// Bring this puzzle's tab to the front (once it exists).
    Focus(PuzzleId),
    /// The year picker chose a set: show it, remember it and fetch its progress.
    SelectSet(u32),
    /// Open the scaffold dialog for a puzzle (optionally one part).
    Scaffold {
        id: PuzzleId,
        part: Option<u8>,
    },
    /// Open the submit confirmation.
    Submit(modals::SubmitDialog),
    /// Open the login dialog.
    Login,
    /// Open the configuration window.
    OpenConfig,
    /// Open the private leaderboards window.
    OpenLeaderboards,
}

/// egui's bundled fonts lack many symbols the UI uses (★ ☆ ✔ …). Append a system symbol font, if
/// one is installed, as the last fallback of both families. Missing fonts are silently skipped.
pub fn install_symbol_fallback(ctx: &egui::Context) {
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
            fonts.font_data.insert(name.clone(), std::sync::Arc::new(egui::FontData::from_owned(bytes)));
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

/// The color of a [`Tone`] in the current theme.
pub fn tone_color(ui: &egui::Ui, tone: Tone) -> egui::Color32 {
    let dark = ui.visuals().dark_mode;
    match (tone, dark) {
        (Tone::Good, true) => egui::Color32::from_rgb(90, 200, 110),
        (Tone::Good, false) => egui::Color32::from_rgb(20, 130, 40),
        (Tone::Bad, _) => ui.visuals().error_fg_color,
        (Tone::Warn, _) => ui.visuals().warn_fg_color,
        (Tone::Busy, true) => egui::Color32::from_rgb(110, 170, 255),
        (Tone::Busy, false) => egui::Color32::from_rgb(20, 90, 200),
        (Tone::Neutral, _) => ui.visuals().weak_text_color(),
    }
}

/// A small colored badge (`PASS`, `FAIL`, …) with an optional tooltip.
pub fn badge_ui(ui: &mut egui::Ui, b: &Badge) -> egui::Response {
    let color = tone_color(ui, b.tone);
    let r = egui::Frame::new()
        .stroke(egui::Stroke::new(1.0, color))
        .corner_radius(egui::CornerRadius::same(3))
        .inner_margin(egui::Margin::symmetric(4, 0))
        .show(ui, |ui| ui.label(egui::RichText::new(&b.text).small().strong().color(color)))
        .response;
    match &b.hint {
        Some(h) => r.on_hover_text(h),
        None => r,
    }
}

/// Collect every text string painted in a frame (headless tests).
pub fn shape_texts(shapes: &[egui::epaint::ClippedShape]) -> Vec<String> {
    fn walk(s: &egui::Shape, out: &mut Vec<String>) {
        match s {
            egui::Shape::Text(t) => out.push(t.galley.text().to_string()),
            egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    for c in shapes {
        walk(&c.shape, &mut out);
    }
    out
}
