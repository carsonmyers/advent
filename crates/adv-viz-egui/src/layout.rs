//! Pure layout math for [`crate::EguiRegistry::scene_ui`].

use adv_protocol::SplitDir;
use egui::{Rect, pos2};

/// Sizes of `n` children sharing `total` points along one axis with `gap` points between
/// neighbours, proportional to `weights`.
///
/// A missing, negative or non-finite weight counts as `1.0`; `0.0` is allowed (that child gets
/// no space). If every weight is zero the space is shared equally. Never returns negative sizes.
pub fn split_sizes(total: f32, n: usize, weights: &[f32], gap: f32) -> Vec<f32> {
    if n == 0 {
        return vec![];
    }
    let avail = (total - gap.max(0.0) * (n - 1) as f32).max(0.0);
    let w: Vec<f32> = (0..n)
        .map(|i| match weights.get(i) {
            Some(&x) if x.is_finite() && x >= 0.0 => x,
            _ => 1.0,
        })
        .collect();
    let sum: f32 = w.iter().sum();
    if sum <= 0.0 {
        return vec![avail / n as f32; n];
    }
    w.iter().map(|x| avail * x / sum).collect()
}

/// Child rects of a split of `rect`: `Horizontal` = side by side, `Vertical` = stacked.
pub fn split_rects(rect: Rect, dir: SplitDir, n: usize, weights: &[f32], gap: f32) -> Vec<Rect> {
    let horizontal = matches!(dir, SplitDir::Horizontal);
    let total = if horizontal { rect.width() } else { rect.height() };
    let mut at = if horizontal { rect.min.x } else { rect.min.y };
    split_sizes(total, n, weights, gap)
        .into_iter()
        .map(|s| {
            let r = if horizontal {
                Rect::from_min_max(pos2(at, rect.min.y), pos2(at + s, rect.max.y))
            } else {
                Rect::from_min_max(pos2(rect.min.x, at), pos2(rect.max.x, at + s))
            };
            at += s + gap;
            r
        })
        .collect()
}
