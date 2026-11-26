//! # adv-viz-egui
//!
//! egui renderers for adv views. **Traits/registry are contract (wave 0); renderers WP 2d.**

use adv_viz::{Scene, View, ViewState};
use std::collections::BTreeMap;
use std::sync::Arc;

/// Per-view UI context (persisted by the caller between frames, keyed by view id).
#[derive(Debug, Clone)]
pub struct EguiCtx {
    /// Unique salt for egui ids (e.g. `"<session>/<view id>"`).
    pub id_salt: String,
    /// Zoom factor for grid-like views (cell size multiplier). Default 1.0.
    pub zoom: f32,
    /// Pan offset in points.
    pub pan: egui::Vec2,
}

impl Default for EguiCtx {
    fn default() -> Self {
        Self { id_salt: String::new(), zoom: 1.0, pan: egui::Vec2::ZERO }
    }
}

pub trait EguiRenderer: Send + Sync {
    fn kind(&self) -> &'static str;
    fn ui(&self, state: &dyn ViewState, ui: &mut egui::Ui, ctx: &mut EguiCtx);
}

#[derive(Clone, Default)]
pub struct EguiRegistry {
    renderers: BTreeMap<String, Arc<dyn EguiRenderer>>,
}

impl EguiRegistry {
    /// Registry with renderers for every built-in primitive. **WP 2d.**
    pub fn builtin() -> Self {
        Self::default()
    }
    pub fn register(&mut self, r: Arc<dyn EguiRenderer>) {
        self.renderers.insert(r.kind().to_string(), r);
    }
    pub fn get(&self, kind: &str) -> Option<&Arc<dyn EguiRenderer>> {
        self.renderers.get(kind)
    }
    /// One view in a titled frame, renderer or JSON fallback. **WP 2d.**
    pub fn view_ui(&self, view: &View, ui: &mut egui::Ui, ctx: &mut EguiCtx) {
        let _ = (view, ui, ctx);
        todo!("WP 2d: EguiRegistry::view_ui")
    }
    /// A scene following its effective layout. **WP 2d.**
    pub fn scene_ui(&self, scene: &Scene, ui: &mut egui::Ui, ctxs: &mut BTreeMap<String, EguiCtx>) {
        let _ = (scene, ui, ctxs);
        todo!("WP 2d: EguiRegistry::scene_ui")
    }
}

/// Style name / `#rrggbb` → color (same semantics as the TUI). **WP 2d.**
pub fn style_color(style: &str) -> egui::Color32 {
    let _ = style;
    todo!("WP 2d: style_color")
}
