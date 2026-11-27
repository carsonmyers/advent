//! Toast notifications: stacked labels in the bottom-right corner that expire on their own.

use crate::logic::Tone;
use std::time::{Duration, Instant};

/// How long a toast stays up.
pub const INFO_TTL: Duration = Duration::from_secs(5);
/// Errors stay longer.
pub const ERROR_TTL: Duration = Duration::from_secs(10);
/// At most this many toasts are kept (oldest dropped).
pub const MAX_TOASTS: usize = 6;

#[derive(Debug, Clone)]
pub struct Toast {
    pub text: String,
    pub tone: Tone,
    pub expires: Instant,
}

#[derive(Debug, Default)]
pub struct Toasts {
    items: Vec<Toast>,
}

impl Toasts {
    pub fn push(&mut self, text: impl Into<String>, tone: Tone, now: Instant) {
        let ttl = if tone == Tone::Bad { ERROR_TTL } else { INFO_TTL };
        self.items.push(Toast { text: text.into(), tone, expires: now + ttl });
        if self.items.len() > MAX_TOASTS {
            let extra = self.items.len() - MAX_TOASTS;
            self.items.drain(..extra);
        }
    }

    /// Drop expired toasts; returns the time until the next expiry (for `request_repaint_after`).
    pub fn prune(&mut self, now: Instant) -> Option<Duration> {
        self.items.retain(|t| t.expires > now);
        self.items.iter().map(|t| t.expires - now).min()
    }

    pub fn items(&self) -> &[Toast] {
        &self.items
    }

    pub fn dismiss(&mut self, index: usize) {
        if index < self.items.len() {
            self.items.remove(index);
        }
    }

    /// Draw the stack (newest at the bottom) and schedule a repaint for the next expiry.
    pub fn ui(&mut self, ctx: &egui::Context) {
        let now = Instant::now();
        if let Some(next) = self.prune(now) {
            ctx.request_repaint_after(next);
        }
        if self.items.is_empty() {
            return;
        }
        let mut dismiss = None;
        egui::Area::new(egui::Id::unique("adv-toasts"))
            .anchor(egui::Align2::RIGHT_BOTTOM, egui::vec2(-12.0, -12.0))
            .order(egui::Order::Foreground)
            .interactable(true)
            .show(ctx, |ui| {
                ui.set_max_width(420.0);
                for (i, t) in self.items.iter().enumerate() {
                    let color = crate::tone_color(ui, t.tone);
                    egui::Frame::popup(ui.style()).stroke(egui::Stroke::new(1.0, color)).show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new(&t.text).color(color));
                            if ui.small_button("✕").on_hover_text("dismiss").clicked() {
                                dismiss = Some(i);
                            }
                        });
                    });
                }
            });
        if let Some(i) = dismiss {
            self.dismiss(i);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expire_and_cap() {
        let t0 = Instant::now();
        let mut t = Toasts::default();
        t.push("a", Tone::Neutral, t0);
        t.push("b", Tone::Bad, t0);
        assert_eq!(t.prune(t0), Some(INFO_TTL));
        assert_eq!(t.prune(t0 + INFO_TTL + Duration::from_millis(1)).map(|d| d < ERROR_TTL), Some(true));
        assert_eq!(t.items().len(), 1);
        assert_eq!(t.items()[0].text, "b");
        assert_eq!(t.prune(t0 + ERROR_TTL), None);
        assert!(t.items().is_empty());
        for i in 0..10 {
            t.push(format!("{i}"), Tone::Good, t0);
        }
        assert_eq!(t.items().len(), MAX_TOASTS);
        assert_eq!(t.items()[0].text, "4");
        t.dismiss(0);
        t.dismiss(99);
        assert_eq!(t.items()[0].text, "5");
    }
}
