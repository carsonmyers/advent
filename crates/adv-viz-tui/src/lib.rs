//! # adv-viz-tui
//!
//! ratatui renderers for adv views. **Traits/registry are contract (wave 0); renderers WP 2c.**
//!
//! Custom kinds register additional renderers (see `adv-viz-custom`). Views whose kind has no
//! renderer (or whose state is `None`) are drawn by [`render_fallback`] as pretty JSON.
//!
//! See `GUIDE.md` in this crate for the per-kind rendering rules, the shared style table and
//! how to write a [`TuiRenderer`] for a custom kind.

use adv_viz::{Scene, View, ViewState};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::widgets::{Block, Widget};
use std::collections::BTreeMap;
use std::sync::Arc;

pub mod kinds;
mod scene;
mod style;
pub mod util;
mod widgets;

pub use scene::split_area;
pub use style::{FOCUS_COLOR, HASH_PALETTE, NAMED_STYLES, contrast_fg, fnv1a32, highlight_style, style_color};
pub use widgets::{TimelineBar, ValuesBar};

/// Per-view render context (persisted by the caller between frames, keyed by view id).
///
/// Renderers clamp `scroll` to the content in place, so a caller can blindly add to it on key
/// presses. Construct with `TuiCtx { focused: true, ..Default::default() }`.
#[derive(Debug, Clone, Default)]
pub struct TuiCtx {
    pub focused: bool,
    /// Scroll offset (x, y) in cells/lines.
    pub scroll: (u16, u16),
    /// Auto-scroll bookkeeping (added in WP 2c): the `scroll` value a renderer last set by
    /// itself (e.g. the `code` renderer following `pc`). While `scroll` still equals it — or it
    /// is `None` — the renderer keeps auto-scrolling; once the user changes `scroll` it stops.
    /// Set it back to `None` to resume following.
    pub auto_scroll: Option<(u16, u16)>,
    /// Grid display mode override (added in WP 2c): `None` = automatic, `Some(true)` = force
    /// half-block compact mode, `Some(false)` = force 1:1 cells.
    pub compact: Option<bool>,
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
        let mut r = Self::default();
        kinds::register_builtin(&mut r);
        r
    }
    pub fn register(&mut self, r: Arc<dyn TuiRenderer>) {
        self.renderers.insert(r.kind().to_string(), r);
    }
    pub fn get(&self, kind: &str) -> Option<&Arc<dyn TuiRenderer>> {
        self.renderers.get(kind)
    }

    /// Render one view with a titled border, choosing the renderer or the fallback. **WP 2c.**
    ///
    /// The border title is ` <title or id> · <kind> `; the border is drawn in
    /// [`FOCUS_COLOR`] (bold) when `ctx.focused`, dark grey otherwise. A view with a state but
    /// no registered renderer shows its state's canonical JSON (`state_to_json`, or `Debug`).
    pub fn render_view(&self, view: &View, area: Rect, buf: &mut Buffer, ctx: &mut TuiCtx) {
        let area = area.intersection(buf.area);
        if area.is_empty() {
            return;
        }
        let title = view.meta.title.as_deref().unwrap_or(&view.meta.id);
        let (border, title_style) = if ctx.focused {
            let s = Style::new().fg(FOCUS_COLOR).add_modifier(Modifier::BOLD);
            (s, s)
        } else {
            (Style::new().fg(Color::DarkGray), Style::new())
        };
        let block = Block::bordered()
            .border_style(border)
            .title(format!(" {title} · {} ", view.meta.kind))
            .title_style(title_style);
        let inner = block.inner(area);
        block.render(area, buf);
        if inner.is_empty() {
            return;
        }
        match (&view.state, self.get(&view.meta.kind)) {
            (Some(state), Some(r)) => r.render(state.as_ref(), inner, buf, ctx),
            (Some(state), None) => {
                let json = adv_viz::primitives::state_to_json(state.as_ref())
                    .unwrap_or_else(|| serde_json::Value::String(format!("{state:?}")));
                util::render_json(&json, inner, buf, ctx);
            }
            (None, _) => render_fallback(view, inner, buf, ctx),
        }
    }

    /// Render a whole scene following its effective layout; `ctxs` keyed by view id. **WP 2c.**
    ///
    /// * If the scene has `values` or `progress`, the **top line** of `area` is a [`ValuesBar`]
    ///   (values left, progress right) and the layout gets the rest.
    /// * Splits use their `weights` as ratios ([`split_area`]); missing weights are equal.
    /// * A layout leaf naming an undeclared view draws a placeholder box.
    /// * A `TuiCtx` is created on demand in `ctxs` for every drawn view.
    pub fn render_scene(&self, scene: &Scene, area: Rect, buf: &mut Buffer, ctxs: &mut BTreeMap<String, TuiCtx>) {
        let mut area = area.intersection(buf.area);
        if area.is_empty() {
            return;
        }
        if !scene.values.is_empty() || scene.progress.is_some() {
            let bar = Rect { height: 1, ..area };
            ValuesBar::from_scene(scene).render(bar, buf);
            area.y += 1;
            area.height -= 1;
        }
        scene::render_node(self, scene, &scene.effective_layout(), area, buf, ctxs, 0);
    }
}

/// JSON fallback renderer. **WP 2c.**
///
/// Draws `view.fallback` as pretty-printed JSON, scrollable in both directions
/// (`ctx.scroll` is clamped). A `null` fallback shows `(no data)`.
pub fn render_fallback(view: &View, area: Rect, buf: &mut Buffer, ctx: &mut TuiCtx) {
    util::render_json(&view.fallback, area, buf, ctx);
}
