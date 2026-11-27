//! Zoom/pan math and interaction shared by the grid and graph renderers.

use crate::EguiCtx;
use egui::{Response, Ui, Vec2};

/// Zoom `zoom` by `factor` keeping the content point under `anchor` (relative to the view's
/// top-left) fixed, where content is drawn at `view.min + pan + p * zoom`. The result is clamped
/// to `[min, max]` and the pan adjusted for the effective factor.
pub fn zoom_about(zoom: f32, pan: Vec2, factor: f32, anchor: Vec2, min: f32, max: f32) -> (f32, Vec2) {
    if !factor.is_finite() || factor <= 0.0 || zoom <= 0.0 {
        return (zoom, pan);
    }
    let new = (zoom * factor).clamp(min, max);
    let f = new / zoom;
    (new, anchor - (anchor - pan) * f)
}

/// Apply drag-to-pan, ctrl+scroll / pinch zoom (about the pointer) and plain scroll pan to `ctx`.
/// `anchor_origin` is the screen point the pan is relative to (top-left of the view for grids,
/// centre for graphs). Returns `true` if `ctx` changed.
pub(crate) fn handle_zoom_pan(
    ui: &Ui,
    resp: &Response,
    ctx: &mut EguiCtx,
    anchor_origin: egui::Pos2,
    min: f32,
    max: f32,
) -> bool {
    let mut changed = false;
    if resp.dragged() {
        let d = resp.drag_delta();
        if d != Vec2::ZERO {
            ctx.pan += d;
            changed = true;
        }
    }
    if resp.contains_pointer() {
        let (zoom_delta, scroll) = ui.input_mut(|i| {
            let z = i.zoom_delta();
            let s = i.smooth_scroll_delta;
            // Consume the scroll so enclosing scroll areas don't also move.
            i.smooth_scroll_delta = Vec2::ZERO;
            (z, s)
        });
        if zoom_delta != 1.0 {
            let anchor = resp.hover_pos().unwrap_or(resp.rect.center()) - anchor_origin;
            let (z, p) = zoom_about(ctx.zoom, ctx.pan, zoom_delta, anchor, min, max);
            ctx.zoom = z;
            ctx.pan = p;
            changed = true;
        } else if scroll != Vec2::ZERO {
            ctx.pan += scroll;
            changed = true;
        }
    }
    if !ctx.zoom.is_finite() || ctx.zoom <= 0.0 {
        ctx.zoom = 1.0;
    }
    if !ctx.pan.x.is_finite() || !ctx.pan.y.is_finite() {
        ctx.pan = Vec2::ZERO;
    }
    changed
}
