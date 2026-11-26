//! # adv-viz-tui
//!
//! ratatui renderers for adv views. **Traits/registry are contract (wave 0); renderers WP 2c.**
//!
//! Custom kinds register additional renderers (see `adv-viz-custom`). Views whose kind has no
//! renderer (or whose state is `None`) are drawn by [`render_fallback`] as pretty JSON.

use adv_viz::{Scene, View, ViewState};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Color;
use std::collections::BTreeMap;
use std::sync::Arc;

/// Per-view render context (persisted by the caller between frames, keyed by view id).
#[derive(Debug, Clone, Default)]
pub struct TuiCtx {
    pub focused: bool,
    /// Scroll offset (x, y) in cells/lines.
    pub scroll: (u16, u16),
}

pub trait TuiRenderer: Send + Sync {
    fn kind(&self) -> &'static str;
    fn render(&self, state: &dyn ViewState, area: Rect, buf: &mut Buffer, ctx: &mut TuiCtx);
}

#[derive(Clone, Default)]
pub struct TuiRegistry {
    renderers: BTreeMap<String, Arc<dyn TuiRenderer>>,
}

impl TuiRegistry {
    /// Registry with renderers for every built-in primitive. **WP 2c.**
    pub fn builtin() -> Self {
        Self::default()
    }
    pub fn register(&mut self, r: Arc<dyn TuiRenderer>) {
        self.renderers.insert(r.kind().to_string(), r);
    }
    pub fn get(&self, kind: &str) -> Option<&Arc<dyn TuiRenderer>> {
        self.renderers.get(kind)
    }

    /// Render one view with a titled border, choosing the renderer or the fallback. **WP 2c.**
    pub fn render_view(&self, view: &View, area: Rect, buf: &mut Buffer, ctx: &mut TuiCtx) {
        let _ = (view, area, buf, ctx);
        todo!("WP 2c: TuiRegistry::render_view")
    }

    /// Render a whole scene following its effective layout; `ctxs` keyed by view id. **WP 2c.**
    pub fn render_scene(&self, scene: &Scene, area: Rect, buf: &mut Buffer, ctxs: &mut BTreeMap<String, TuiCtx>) {
        let _ = (scene, area, buf, ctxs);
        todo!("WP 2c: TuiRegistry::render_scene")
    }
}

/// JSON fallback renderer. **WP 2c.**
pub fn render_fallback(view: &View, area: Rect, buf: &mut Buffer, ctx: &mut TuiCtx) {
    let _ = (view, area, buf, ctx);
    todo!("WP 2c: render_fallback")
}

/// Resolve a style name / `#rrggbb` / palette value to a color (see
/// `adv_protocol::views::styles`; unknown names hash to a stable color). **WP 2c.**
pub fn style_color(style: &str) -> Color {
    let _ = style;
    todo!("WP 2c: style_color")
}
