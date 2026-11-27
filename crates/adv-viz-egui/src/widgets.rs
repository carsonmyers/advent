//! Small reusable widgets for the GUI app: timeline bar, kind badge, JSON fallback, values strip.

use adv_viz::Scene;
use adv_viz::primitives::display_value;
use egui::{CornerRadius, Frame, Margin, RichText, ScrollArea, Slider, Ui};
use serde_json::Value;

/// Pretty JSON is truncated to this many bytes in [`json_ui`].
pub const JSON_FALLBACK_MAX_BYTES: usize = 64 * 1024;

/// What [`timeline_ui`] changed this frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TimelineResponse {
    /// `current` changed (by the user or by playback).
    pub changed: bool,
    /// `playing` was toggled by the user.
    pub play_toggled: bool,
}

/// A timeline bar: first / previous / play-pause / next / last buttons, a slider over
/// `0..len`, `i / len` and the current frame's label (`labels(i)`).
///
/// While `*playing`, each call advances `current` by one frame (stopping at the end) and
/// requests a repaint, so playback speed is the caller's repaint rate; callers wanting a fixed
/// speed can advance `current` themselves and pass `playing = false`. `current` is clamped to
/// `len - 1`. With `len == 0` it shows "no frames" and resets `current` to 0.
pub fn timeline_ui(
    ui: &mut Ui,
    len: usize,
    current: &mut usize,
    playing: &mut bool,
    labels: impl Fn(usize) -> Option<String>,
) -> TimelineResponse {
    let mut r = TimelineResponse::default();
    if len == 0 {
        if *current != 0 {
            *current = 0;
            r.changed = true;
        }
        *playing = false;
        ui.weak("no frames");
        return r;
    }
    let before = *current;
    *current = (*current).min(len - 1);
    ui.horizontal(|ui| {
        if ui.small_button("|<").on_hover_text("first frame").clicked() {
            *current = 0;
        }
        if ui.small_button("<").on_hover_text("previous frame").clicked() {
            *current = current.saturating_sub(1);
        }
        let play_label = if *playing { "pause" } else { "play" };
        if ui.small_button(play_label).clicked() {
            *playing = !*playing;
            r.play_toggled = true;
            if *playing && *current + 1 >= len {
                *current = 0;
            }
        }
        if ui.small_button(">").on_hover_text("next frame").clicked() {
            *current = (*current + 1).min(len - 1);
        }
        if ui.small_button(">|").on_hover_text("last frame").clicked() {
            *current = len - 1;
        }
        if *playing && !r.play_toggled {
            if *current + 1 < len {
                *current += 1;
            } else {
                *playing = false;
            }
            ui.ctx().request_repaint();
        }
        let width = (ui.available_width() - 160.0).max(80.0);
        ui.spacing_mut().slider_width = width;
        ui.add(Slider::new(current, 0..=len - 1).show_value(false));
        ui.monospace(format!("{}/{}", *current + 1, len));
        if let Some(l) = labels(*current) {
            ui.weak(l);
        }
    });
    r.changed = *current != before;
    r
}

/// A small rounded badge with the view kind.
pub fn kind_badge(ui: &mut Ui, kind: &str) {
    Frame::new()
        .fill(ui.visuals().faint_bg_color)
        .stroke(ui.visuals().widgets.noninteractive.bg_stroke)
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin::symmetric(4, 0))
        .show(ui, |ui| {
            ui.label(RichText::new(kind).small().monospace());
        });
}

/// Pretty JSON, truncated at a char boundary to `max` bytes (with a note).
pub fn pretty_json(v: &Value, max: usize) -> String {
    let mut s = serde_json::to_string_pretty(v).unwrap_or_else(|e| format!("<unserializable: {e}>"));
    if s.len() > max {
        let mut cut = max;
        while !s.is_char_boundary(cut) {
            cut -= 1;
        }
        let total = s.len();
        s.truncate(cut);
        s.push_str(&format!("\n… ({} more bytes)", total - cut));
    }
    s
}

/// Collapsible pretty JSON (open by default) in a scroll area.
pub fn json_ui(ui: &mut Ui, id_salt: &str, heading: &str, v: &Value) {
    egui::CollapsingHeader::new(heading).id_salt(("adv-json", id_salt)).default_open(true).show(ui, |ui| {
        ScrollArea::both().id_salt(("adv-json-scroll", id_salt)).auto_shrink([false, true]).show(ui, |ui| {
            ui.add(
                egui::Label::new(RichText::new(pretty_json(v, JSON_FALLBACK_MAX_BYTES)).monospace())
                    .wrap_mode(egui::TextWrapMode::Extend),
            );
        });
    });
}

/// Watched values (`name: value`) and the progress bar, wrapped on one strip. Draws nothing
/// when the scene has neither. Returns whether anything was drawn.
pub fn values_strip(ui: &mut Ui, scene: &Scene) -> bool {
    if scene.values.is_empty() && scene.progress.is_none() {
        return false;
    }
    ui.horizontal_wrapped(|ui| {
        if let Some((done, total, label)) = &scene.progress {
            let text = match (label, total) {
                (Some(l), Some(t)) => format!("{l} {done}/{t}"),
                (None, Some(t)) => format!("{done}/{t}"),
                (Some(l), None) => format!("{l} {done}"),
                (None, None) => done.to_string(),
            };
            match total {
                Some(t) if *t > 0 => {
                    let frac = (*done as f64 / *t as f64).clamp(0.0, 1.0) as f32;
                    ui.add(egui::ProgressBar::new(frac).desired_width(180.0).text(text));
                }
                _ => {
                    ui.monospace(text);
                }
            }
        }
        for (k, v) in &scene.values {
            ui.label(RichText::new(format!("{k}:")).weak());
            ui.monospace(display_value(v));
            ui.add_space(6.0);
        }
    });
    ui.separator();
    true
}
