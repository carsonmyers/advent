//! # adv-viz-egui
//!
//! egui renderers for adv views. **Traits/registry are contract (wave 0); renderers WP 2d.**
//!
//! [`EguiRegistry::builtin`] has a renderer for every built-in kind; [`EguiRegistry::view_ui`]
//! draws one view in a titled frame (JSON fallback for kinds without a renderer) and
//! [`EguiRegistry::scene_ui`] draws a whole [`Scene`] following its layout. See `GUIDE.md`.

use adv_protocol::LayoutNode;
use adv_viz::{Scene, View, ViewState};
use egui::{Frame, Layout, Margin, Rect, RichText, Sense, Ui, UiBuilder};
use std::collections::BTreeMap;
use std::sync::Arc;

pub mod graph;
pub mod grid;
pub mod layout;
pub mod nav;
pub mod simple;
pub mod style;
pub mod widgets;

pub use graph::{GraphRenderer, graph_layout};
pub use grid::{GridRenderer, cell_at, fit_view, visible_range};
pub use layout::{split_rects, split_sizes};
pub use nav::zoom_about;
pub use simple::{
    ArrayRenderer, CodeRenderer, MapRenderer, MemoryRenderer, SeriesRenderer, TextRenderer, TreeRenderer,
};
pub use style::{HASH_PALETTE, NAMED_STYLES, contrast_text_color, fnv1a32, parse_hex_color};
pub use widgets::{TimelineResponse, json_ui, kind_badge, timeline_ui, values_strip};

/// Gap between the cells of a split, in points.
pub const SPLIT_GAP: f32 = 4.0;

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
        let mut r = Self::default();
        r.register(Arc::new(TextRenderer));
        r.register(Arc::new(GridRenderer::new()));
        r.register(Arc::new(ArrayRenderer));
        r.register(Arc::new(MapRenderer));
        r.register(Arc::new(TreeRenderer));
        r.register(Arc::new(GraphRenderer));
        r.register(Arc::new(CodeRenderer));
        r.register(Arc::new(MemoryRenderer));
        r.register(Arc::new(SeriesRenderer));
        r
    }
    pub fn register(&mut self, r: Arc<dyn EguiRenderer>) {
        self.renderers.insert(r.kind().to_string(), r);
    }
    pub fn get(&self, kind: &str) -> Option<&Arc<dyn EguiRenderer>> {
        self.renderers.get(kind)
    }
    /// Registered kind names.
    pub fn kinds(&self) -> impl Iterator<Item = &str> {
        self.renderers.keys().map(String::as_str)
    }

    /// One view in a titled frame, renderer or JSON fallback. **WP 2d.**
    ///
    /// The header shows the title (or the id) and a kind badge. The body is the kind's renderer
    /// when the view has state and a renderer is registered; otherwise collapsible pretty JSON
    /// (`View::fallback` for unknown kinds, the canonical state dump for registered kinds without
    /// an egui renderer). When the available height is bounded the frame fills the available
    /// space. An empty `ctx.id_salt` is set to the view id.
    pub fn view_ui(&self, view: &View, ui: &mut egui::Ui, ctx: &mut EguiCtx) {
        if ctx.id_salt.is_empty() {
            ctx.id_salt = view.meta.id.clone();
        }
        let salt = ctx.id_salt.clone();
        ui.push_id(("adv-view", &salt), |ui| {
            let fill_available = ui.available_height().is_finite() && ui.available_height() < 10_000.0;
            Frame::group(ui.style()).inner_margin(Margin::same(4)).show(ui, |ui| {
                if fill_available {
                    ui.set_min_size(ui.available_size());
                }
                ui.horizontal(|ui| {
                    let title = view.meta.title.as_deref().unwrap_or(&view.meta.id);
                    ui.label(RichText::new(title).strong());
                    widgets::kind_badge(ui, &view.meta.kind);
                    if view.meta.title.is_some() {
                        ui.weak(&view.meta.id);
                    }
                });
                match (&view.state, self.get(&view.meta.kind)) {
                    (Some(state), Some(r)) => r.ui(state.as_ref(), ui, ctx),
                    (Some(state), None) => {
                        let v = adv_viz::primitives::state_to_json(state.as_ref())
                            .unwrap_or_else(|| serde_json::Value::String(format!("{state:?}")));
                        json_ui(ui, &salt, "state (no egui renderer)", &v);
                    }
                    (None, _) => {
                        if view.fallback.is_null() {
                            ui.weak(format!("unknown kind {:?}: no data yet", view.meta.kind));
                        } else {
                            json_ui(ui, &salt, &format!("{} (raw JSON)", view.meta.kind), &view.fallback);
                        }
                    }
                }
            });
        });
    }

    /// A scene following its effective layout. **WP 2d.**
    ///
    /// A values/progress strip goes on top (if the scene has any), then the layout fills the
    /// remaining space: horizontal splits are columns and vertical splits rows, sized by
    /// [`split_rects`] from the split's weights. `ctxs` is keyed by view id; missing entries are
    /// created with `id_salt` = view id.
    pub fn scene_ui(&self, scene: &Scene, ui: &mut egui::Ui, ctxs: &mut BTreeMap<String, EguiCtx>) {
        widgets::values_strip(ui, scene);
        if scene.views.is_empty() && scene.layout.is_none() {
            ui.weak("no views");
            return;
        }
        let mut rect = ui.available_rect_before_wrap();
        if !rect.height().is_finite() || rect.height() > 10_000.0 {
            rect.set_height(600.0);
        }
        if !rect.width().is_finite() || rect.width() > 10_000.0 {
            rect.set_width(800.0);
        }
        ui.allocate_rect(rect, Sense::hover());
        let layout = scene.effective_layout();
        let mut path = String::from("root");
        self.node_ui(&layout, scene, ui, rect, ctxs, &mut path);
    }

    fn node_ui(
        &self,
        node: &LayoutNode,
        scene: &Scene,
        ui: &mut Ui,
        rect: Rect,
        ctxs: &mut BTreeMap<String, EguiCtx>,
        path: &mut String,
    ) {
        match node {
            LayoutNode::View { view } => {
                let mut child = ui.new_child(
                    UiBuilder::new()
                        .max_rect(rect)
                        .id_salt(("adv-leaf", path.as_str(), view.as_str()))
                        .layout(Layout::top_down(egui::Align::Min)),
                );
                child.set_clip_rect(rect.intersect(ui.clip_rect()));
                match scene.view(view) {
                    Some(v) => {
                        let ctx = ctxs
                            .entry(view.clone())
                            .or_insert_with(|| EguiCtx { id_salt: view.clone(), ..Default::default() });
                        self.view_ui(v, &mut child, ctx);
                    }
                    None => {
                        child.weak(format!("missing view {view:?}"));
                    }
                }
            }
            LayoutNode::Split { split, children, weights } => {
                let rects = split_rects(rect, *split, children.len(), weights, SPLIT_GAP);
                for (i, (c, r)) in children.iter().zip(rects).enumerate() {
                    let len = path.len();
                    path.push_str(&format!("/{i}"));
                    self.node_ui(c, scene, ui, r, ctxs, path);
                    path.truncate(len);
                }
            }
        }
    }
}

/// Style name / `#rrggbb` → color (same semantics as the TUI). **WP 2d.**
///
/// See [`style::style_color`]: named styles map to [`NAMED_STYLES`], `#rrggbb` is parsed and
/// other names hash (FNV-1a 32) into [`HASH_PALETTE`].
pub fn style_color(style: &str) -> egui::Color32 {
    style::style_color(style)
}
