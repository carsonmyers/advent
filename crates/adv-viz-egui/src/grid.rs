//! The `grid` renderer: a painter-based, zoomable, culled cell grid.
//!
//! Cells are drawn at `rect.min + pan + (x, y) * cell` with `cell = GRID_BASE_CELL * zoom`.
//! Two paint paths:
//! * **shapes** (cells ≥ [`SHAPE_MIN_CELL`] px and at most [`SHAPE_MAX_VISIBLE`] visible cells):
//!   one mesh of cell fills for the visible range only, highlight overlays, glyphs when cells
//!   are ≥ [`GLYPH_MIN_CELL`] px, markers as labels;
//! * **texture** (otherwise, i.e. zoomed far out / huge grids): the whole grid (base colors with
//!   highlights baked in) is rendered into one `ColorImage`, uploaded once and cached by a content
//!   hash, then drawn as a single textured rect. Grids larger than the max texture side are
//!   down-sampled.

use crate::nav::handle_zoom_pan;
use crate::style::{blend, contrast_text_color, style_color};
use crate::{EguiCtx, EguiRenderer};
use adv_viz::ViewState;
use adv_viz::primitives::{FxHasher, GridState};
use egui::{
    Align2, Color32, ColorImage, FontId, Id, Mesh, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, TextureHandle,
    TextureOptions, Ui, Vec2, pos2, vec2,
};
use std::collections::HashMap;
use std::hash::Hasher;
use std::ops::Range;
use std::sync::Mutex;

/// Cell size in points at zoom 1.0.
pub const GRID_BASE_CELL: f32 = 16.0;
/// Zoom limits (cell size = `GRID_BASE_CELL * zoom`).
pub const GRID_MIN_ZOOM: f32 = 1.0 / 4096.0;
pub const GRID_MAX_ZOOM: f32 = 16.0;
/// Below this cell size (points) the texture path is used.
pub const SHAPE_MIN_CELL: f32 = 3.0;
/// Above this many visible cells the texture path is used.
pub const SHAPE_MAX_VISIBLE: usize = 60_000;
/// Glyphs are drawn only when cells are at least this big…
pub const GLYPH_MIN_CELL: f32 = 11.0;
/// …and at most this many cells are visible.
pub const GLYPH_MAX_VISIBLE: usize = 8_000;
/// Highlight overlay opacity over the base cell color.
const HIGHLIGHT_ALPHA: f32 = 0.8;
/// Texture cache entries unused for this many passes are dropped.
const TEX_EVICT_PASSES: u64 = 600;

/// Column and row ranges of cells (at least partly) visible in a view of `view` points, for a
/// `w × h` grid drawn at offset `pan` with `cell`-point cells. Empty ranges when nothing shows.
pub fn visible_range(view: Vec2, pan: Vec2, cell: f32, w: usize, h: usize) -> (Range<usize>, Range<usize>) {
    if cell <= 0.0 || !cell.is_finite() || w == 0 || h == 0 {
        return (0..0, 0..0);
    }
    let axis = |size: f32, pan: f32, n: usize| -> Range<usize> {
        let lo = (-pan / cell).floor();
        let hi = ((size - pan) / cell).ceil();
        let lo = lo.clamp(0.0, n as f32) as usize;
        let hi = hi.clamp(0.0, n as f32) as usize;
        if hi <= lo { 0..0 } else { lo..hi }
    };
    (axis(view.x, pan.x, w), axis(view.y, pan.y, h))
}

/// Zoom and pan that fit a `w × h` grid into `view`, centred, for base cell size `base`.
/// Returns `(1.0, ZERO)` for an empty grid or view.
pub fn fit_view(view: Vec2, w: usize, h: usize, base: f32) -> (f32, Vec2) {
    if w == 0 || h == 0 || view.x <= 0.0 || view.y <= 0.0 || base <= 0.0 {
        return (1.0, Vec2::ZERO);
    }
    let cell = (view.x / w as f32).min(view.y / h as f32);
    let zoom = (cell / base).clamp(GRID_MIN_ZOOM, GRID_MAX_ZOOM);
    let cell = base * zoom;
    let pan = (view - vec2(w as f32, h as f32) * cell) * 0.5;
    (zoom, pan)
}

/// Largest zoom applied automatically on first display (small grids are enlarged up to this).
pub const GRID_MAX_FIRST_ZOOM: f32 = 3.0;

/// The initial view: [`fit_view`], with the zoom capped at [`GRID_MAX_FIRST_ZOOM`] (centred).
pub fn first_view(view: Vec2, w: usize, h: usize, base: f32) -> (f32, Vec2) {
    let (zoom, pan) = fit_view(view, w, h, base);
    if zoom <= GRID_MAX_FIRST_ZOOM || w == 0 || h == 0 {
        return (zoom, pan);
    }
    let cell = base * GRID_MAX_FIRST_ZOOM;
    (GRID_MAX_FIRST_ZOOM, (view - vec2(w as f32, h as f32) * cell) * 0.5)
}

/// The cell under `rel` (a point relative to the view's top-left), if any.
pub fn cell_at(rel: Vec2, pan: Vec2, cell: f32, w: usize, h: usize) -> Option<(usize, usize)> {
    if cell <= 0.0 {
        return None;
    }
    let p = (rel - pan) / cell;
    if p.x < 0.0 || p.y < 0.0 || !p.x.is_finite() || !p.y.is_finite() {
        return None;
    }
    let (x, y) = (p.x as usize, p.y as usize);
    (x < w && y < h).then_some((x, y))
}

/// Base color of a cell value with no palette entry: blank cells (`" "`, `"."`, `""`) are
/// unfilled, `#` is a neutral wall gray, anything else gets its hashed style color, muted.
fn default_symbol_color(sym: &str, bg: Color32) -> Option<Color32> {
    match sym {
        "" | " " | "." => None,
        "#" => Some(blend(bg, Color32::from_gray(0x80), 0.85)),
        s => Some(blend(bg, style_color(s), 0.6)),
    }
}

/// Per-symbol-id base fill (`None` = background).
pub(crate) fn symbol_colors(g: &GridState, bg: Color32) -> Vec<Option<Color32>> {
    g.symbols()
        .iter()
        .map(|s| match g.palette_style(s) {
            Some(st) => Some(style_color(st)),
            None => default_symbol_color(s, bg),
        })
        .collect()
}

/// Content hash of everything the texture depends on.
fn content_hash(g: &GridState, colors: &[Option<Color32>], bg: Color32, sample: usize) -> u64 {
    let mut h = FxHasher::default();
    h.write_usize(g.width());
    h.write_usize(g.height());
    h.write_usize(sample);
    h.write_u32(u32::from_le_bytes(bg.to_array()));
    for c in colors {
        h.write_u32(c.map_or(0, |c| u32::from_le_bytes(c.to_array()) | 1));
    }
    for pair in g.cell_ids().chunks(2) {
        let a = pair[0] as u64;
        let b = pair.get(1).copied().unwrap_or(u32::MAX) as u64;
        h.write_u64(a | (b << 32));
    }
    // Highlights: order-independent combination over (style, key, is-winning-style).
    let hl = g.highlights();
    if !hl.is_empty() {
        let mut acc: u64 = 0;
        for (style, &(x, y)) in hl.iter() {
            let mut e = FxHasher::default();
            e.write(style.as_bytes());
            e.write_i64(x);
            e.write_i64(y);
            e.write_u8((g.highlight_of(x, y) == Some(style)) as u8);
            acc = acc.wrapping_add(e.finish() | 1);
        }
        h.write_u64(acc);
        h.write_usize(hl.len());
    }
    h.finish()
}

fn build_image(g: &GridState, colors: &[Option<Color32>], bg: Color32, sample: usize) -> ColorImage {
    let (w, h) = (g.width(), g.height());
    let tw = w.div_ceil(sample);
    let th = h.div_ceil(sample);
    let has_hl = !g.highlights().is_empty();
    let mut px = Vec::with_capacity(tw * th);
    for ty in 0..th {
        let y = ty * sample;
        let row = g.row_ids(y);
        for tx in 0..tw {
            let x = tx * sample;
            let base = colors.get(row[x] as usize).copied().flatten().unwrap_or(bg);
            let c = if has_hl {
                match g.highlight_of(x as i64, y as i64) {
                    Some(st) => blend(base, style_color(st), HIGHLIGHT_ALPHA),
                    None => base,
                }
            } else {
                base
            };
            px.push(c);
        }
    }
    ColorImage::new([tw, th], px)
}

struct TexEntry {
    hash: u64,
    tex: TextureHandle,
    last_pass: u64,
}

/// Renderer for `grid` views. Holds a texture cache for the zoomed-out path.
#[derive(Default)]
pub struct GridRenderer {
    textures: Mutex<HashMap<Id, TexEntry>>,
}

impl GridRenderer {
    pub fn new() -> Self {
        Self::default()
    }

    fn texture(
        &self,
        ui: &Ui,
        id: Id,
        g: &GridState,
        colors: &[Option<Color32>],
        bg: Color32,
    ) -> Option<TextureHandle> {
        let max_side = ui.ctx().input(|i| i.max_texture_side).clamp(1, 8192);
        let sample = g.width().max(g.height()).div_ceil(max_side).max(1);
        let hash = content_hash(g, colors, bg, sample);
        let pass = ui.ctx().cumulative_pass_nr();
        let mut cache = self.textures.lock().ok()?;
        cache.retain(|_, e| e.last_pass + TEX_EVICT_PASSES >= pass);
        if let Some(e) = cache.get_mut(&id) {
            e.last_pass = pass;
            if e.hash != hash {
                e.tex.set(build_image(g, colors, bg, sample), TextureOptions::NEAREST);
                e.hash = hash;
            }
            return Some(e.tex.clone());
        }
        let tex = ui.ctx().load_texture(
            format!("adv-grid-{id:?}"),
            build_image(g, colors, bg, sample),
            TextureOptions::NEAREST,
        );
        cache.insert(id, TexEntry { hash, tex: tex.clone(), last_pass: pass });
        Some(tex)
    }

    /// Number of cached textures (for tests).
    pub fn cached_textures(&self) -> usize {
        self.textures.lock().map_or(0, |c| c.len())
    }
}

/// Size a painter-based renderer should take: the available space, bounded and non-degenerate.
pub(crate) fn canvas_size(ui: &Ui, fallback_h: f32) -> Vec2 {
    let a = ui.available_size();
    let w = if a.x.is_finite() && a.x > 1.0 { a.x } else { 400.0 };
    let h = if a.y.is_finite() && a.y > 1.0 && a.y < 10_000.0 { a.y } else { fallback_h };
    vec2(w.max(32.0), h.max(48.0))
}

impl EguiRenderer for GridRenderer {
    fn kind(&self) -> &'static str {
        adv_protocol::views::kinds::GRID
    }

    fn ui(&self, state: &dyn ViewState, ui: &mut Ui, ctx: &mut EguiCtx) {
        let Some(g) = state.as_any().downcast_ref::<GridState>() else {
            ui.weak("grid: unexpected state type");
            return;
        };
        let id = ui.make_persistent_id(("adv-grid", &ctx.id_salt));
        let size = canvas_size(ui, 400.0);
        let (resp, painter) = ui.allocate_painter(size, Sense::click_and_drag());
        let rect = resp.rect;
        let (w, h) = (g.width(), g.height());

        // First display (untouched view): fit the grid to the canvas — shrinking large grids, and
        // enlarging small ones up to GRID_MAX_FIRST_ZOOM so a 4×2 sample isn't a speck in a corner.
        // While the user hasn't zoomed/panned (the view is still what we last set automatically),
        // re-fit whenever the canvas or grid size changes, so a resize never strands the grid
        // off-screen.
        let fitted_id = id.with("fitted");
        if w > 0 && h > 0 {
            // (zoom, pan, canvas size, grid size) of the last automatic fit.
            let last: Option<(f32, Vec2, Vec2, (usize, usize))> = ui.data(|d| d.get_temp(fitted_id));
            let untouched = match last {
                None => ctx.zoom == 1.0 && ctx.pan == Vec2::ZERO,
                Some((z, p, _, _)) => ctx.zoom == z && ctx.pan == p,
            };
            let changed = last.is_none_or(|(_, _, s, g)| s != rect.size() || g != (w, h));
            if untouched && changed {
                (ctx.zoom, ctx.pan) = first_view(rect.size(), w, h, GRID_BASE_CELL);
                let rec = (ctx.zoom, ctx.pan, rect.size(), (w, h));
                ui.data_mut(|d| d.insert_temp(fitted_id, rec));
            } else if !untouched && last.is_some() {
                // The user took over; stop auto-fitting (double-click re-fits on demand).
                ui.data_mut(|d| d.remove::<(f32, Vec2, Vec2, (usize, usize))>(fitted_id));
            }
        }
        if resp.double_clicked() {
            (ctx.zoom, ctx.pan) = fit_view(rect.size(), w, h, GRID_BASE_CELL);
        }
        handle_zoom_pan(ui, &resp, ctx, rect.min, GRID_MIN_ZOOM, GRID_MAX_ZOOM);

        let visuals = ui.visuals().clone();
        let bg = visuals.extreme_bg_color;
        painter.rect_filled(rect, 0.0, bg);
        if w == 0 || h == 0 {
            painter.text(
                rect.center(),
                Align2::CENTER_CENTER,
                "(empty grid)",
                FontId::proportional(12.0),
                visuals.weak_text_color(),
            );
            return;
        }

        let cell = GRID_BASE_CELL * ctx.zoom;
        let origin = rect.min + ctx.pan;
        let (xs, ys) = visible_range(rect.size(), ctx.pan, cell, w, h);
        let visible = xs.len() * ys.len();
        let colors = symbol_colors(g, bg);
        let cell_rect =
            |x: usize, y: usize| Rect::from_min_size(origin + vec2(x as f32, y as f32) * cell, Vec2::splat(cell));

        if cell >= SHAPE_MIN_CELL && visible <= SHAPE_MAX_VISIBLE {
            let inset = if cell >= 8.0 { 0.5 } else { 0.0 };
            let has_hl = !g.highlights().is_empty();
            let mut mesh = Mesh::default();
            for y in ys.clone() {
                let row = g.row_ids(y);
                for x in xs.clone() {
                    let base = colors.get(row[x] as usize).copied().flatten();
                    let hl = if has_hl { g.highlight_of(x as i64, y as i64) } else { None };
                    let fill = match (base, hl) {
                        (b, Some(st)) => Some(blend(b.unwrap_or(bg), style_color(st), HIGHLIGHT_ALPHA)),
                        (Some(b), None) => Some(b),
                        (None, None) => None,
                    };
                    if let Some(c) = fill {
                        mesh.add_colored_rect(cell_rect(x, y).shrink(inset), c);
                    }
                }
            }
            painter.add(Shape::mesh(mesh));

            if cell >= GLYPH_MIN_CELL && visible <= GLYPH_MAX_VISIBLE {
                for y in ys.clone() {
                    let row = g.row_ids(y);
                    for x in xs.clone() {
                        let sid = row[x];
                        let sym = g.symbol(sid);
                        if sym.trim().is_empty() || g.marker_at(x as i64, y as i64).is_some() {
                            continue;
                        }
                        let hl = g.highlight_of(x as i64, y as i64);
                        let fill = match (colors.get(sid as usize).copied().flatten(), hl) {
                            (b, Some(st)) => Some(blend(b.unwrap_or(bg), style_color(st), HIGHLIGHT_ALPHA)),
                            (b, None) => b,
                        };
                        let color = fill.map_or(visuals.text_color(), contrast_text_color);
                        let n = sym.chars().count().max(1) as f32;
                        let size = (cell * 0.7).min(cell * 1.15 / n).max(4.0);
                        painter.text(
                            cell_rect(x, y).center(),
                            Align2::CENTER_CENTER,
                            sym,
                            FontId::monospace(size),
                            color,
                        );
                    }
                }
            }
        } else if let Some(tex) = self.texture(ui, id, g, &colors, bg) {
            let full = Rect::from_min_size(origin, vec2(w as f32, h as f32) * cell);
            painter.image(tex.id(), full, Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)), Color32::WHITE);
        }

        // Markers (in bounds and visible).
        for m in g.markers() {
            if m.x < 0 || m.y < 0 {
                continue;
            }
            let (x, y) = (m.x as usize, m.y as usize);
            if !xs.contains(&x) || !ys.contains(&y) {
                continue;
            }
            let r = cell_rect(x, y);
            let color = m.style.as_deref().map_or(visuals.strong_text_color(), style_color);
            if cell >= 8.0 {
                let size = (cell * 0.75).clamp(8.0, 18.0);
                let galley =
                    painter.layout_no_wrap(m.label.clone(), FontId::monospace(size), contrast_text_color(color));
                let pill =
                    Rect::from_center_size(r.center(), galley.size() + vec2(4.0, 0.0)).union(r.shrink(cell * 0.1));
                painter.rect_filled(pill, 3.0, color);
                painter.galley(pill.center() - galley.size() * 0.5, galley, color);
            } else {
                painter.circle_filled(r.center(), (cell * 0.5).max(2.0), color);
            }
        }

        // Hover: outline + tooltip.
        if let Some(p) = resp.hover_pos()
            && !resp.dragged()
            && let Some((x, y)) = cell_at(p - rect.min, ctx.pan, cell, w, h)
        {
            let r = cell_rect(x, y);
            if cell >= 4.0 {
                painter.rect_stroke(r, 0.0, Stroke::new(1.5, visuals.strong_text_color()), StrokeKind::Inside);
            }
            let (xi, yi) = (x as i64, y as i64);
            let value = g.get(xi, yi).to_string();
            let styles: Vec<String> = g.highlights().styles_of(&(xi, yi)).into_iter().map(str::to_string).collect();
            let marker = g.marker_at(xi, yi).map(|m| m.label.clone());
            resp.on_hover_ui_at_pointer(|ui| {
                ui.monospace(format!("({x}, {y})"));
                ui.monospace(format!("value: {value:?}"));
                if let Some(st) = styles.first() {
                    ui.horizontal(|ui| {
                        ui.label("highlight:");
                        ui.colored_label(style_color(st), st);
                        if styles.len() > 1 {
                            ui.weak(format!("(also {})", styles[1..].join(", ")));
                        }
                    });
                }
                if let Some(m) = marker {
                    ui.monospace(format!("marker: {m}"));
                }
            });
        }
    }
}
