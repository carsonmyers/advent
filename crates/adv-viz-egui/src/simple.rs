//! Renderers for `text`, `array`, `map`, `tree`, `code`, `memory` and `series`.

use crate::grid::canvas_size;
use crate::style::{contrast_text_color, highlight_fill, style_color};
use crate::{EguiCtx, EguiRenderer};
use adv_protocol::views::kinds;
use adv_viz::ViewState;
use adv_viz::primitives::{
    ArrayState, CodeState, MapState, MemoryState, SeriesState, TextState, TreeState, display_value,
};
use egui::{
    Align2, Color32, FontId, Label, Pos2, Rect, RichText, ScrollArea, Sense, Stroke, StrokeKind, TextStyle,
    TextWrapMode, Ui, Vec2, pos2, vec2,
};
use std::collections::{BTreeMap, HashSet};

macro_rules! downcast_or_return {
    ($state:expr, $ty:ty, $ui:expr) => {
        match $state.as_any().downcast_ref::<$ty>() {
            Some(s) => s,
            None => {
                $ui.weak(concat!(stringify!($ty), ": unexpected state type"));
                return;
            }
        }
    };
}

fn mono(ui: &Ui) -> FontId {
    TextStyle::Monospace.resolve(ui.style())
}

/// Width of one monospace character, in points.
pub(crate) fn char_width(ui: &Ui) -> f32 {
    ui.painter().layout_no_wrap("0".into(), mono(ui), Color32::WHITE).size().x.max(1.0)
}

fn row_height(ui: &Ui) -> f32 {
    ui.text_style_height(&TextStyle::Monospace).max(1.0)
}

/// Truncate to `max` chars with an ellipsis.
pub(crate) fn ellipsize(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let mut t: String = s.chars().take(max.saturating_sub(1)).collect();
        t.push('…');
        t
    }
}

// ------------------------------------------------------------------------------------- text

/// `text`: monospace label in a two-way scroll area.
#[derive(Default)]
pub struct TextRenderer;

impl EguiRenderer for TextRenderer {
    fn kind(&self) -> &'static str {
        kinds::TEXT
    }
    fn ui(&self, state: &dyn ViewState, ui: &mut Ui, ctx: &mut EguiCtx) {
        let t = downcast_or_return!(state, TextState, ui);
        ScrollArea::both().id_salt(("adv-text", &ctx.id_salt)).auto_shrink([false, false]).show(ui, |ui| {
            ui.add(Label::new(RichText::new(t.text()).monospace()).wrap_mode(TextWrapMode::Extend));
        });
    }
}

// ------------------------------------------------------------------------------------ array

/// `array`: a horizontal strip of cells (index above, value, pointer names below).
#[derive(Default)]
pub struct ArrayRenderer;

impl EguiRenderer for ArrayRenderer {
    fn kind(&self) -> &'static str {
        kinds::ARRAY
    }
    fn ui(&self, state: &dyn ViewState, ui: &mut Ui, ctx: &mut EguiCtx) {
        let a = downcast_or_return!(state, ArrayState, ui);
        let cw = char_width(ui);
        let rh = row_height(ui);
        // Fixed cell width from the widest of the first 1000 items (3..=16 chars).
        let chars = (0..a.len().min(1000))
            .filter_map(|i| a.item_text(i).map(|t| t.chars().count()))
            .chain(std::iter::once(a.len().saturating_sub(1).to_string().len()))
            .max()
            .unwrap_or(1)
            .clamp(3, 16);
        let cell_w = chars as f32 * cw + 10.0;
        let mut by_index: BTreeMap<usize, Vec<&str>> = BTreeMap::new();
        for (name, i) in a.pointers() {
            by_index.entry(i).or_default().push(name);
        }
        let ptr_rows = by_index.values().map(Vec::len).max().unwrap_or(0);
        // Pointers may point one past the end (e.g. `hi = len`); give them a slot.
        let slots = a.len().max(by_index.keys().next_back().map_or(0, |&i| i + 1)).min(a.len() + 1);
        let cell_h = rh + 8.0;
        let total = vec2(slots as f32 * cell_w, rh + cell_h + ptr_rows as f32 * rh + 4.0);
        if a.is_empty() && by_index.is_empty() {
            ui.weak("(empty array)");
            return;
        }
        let font = mono(ui);
        let small = FontId::monospace((font.size * 0.8).max(8.0));
        let visuals = ui.visuals().clone();
        ScrollArea::horizontal().id_salt(("adv-array", &ctx.id_salt)).auto_shrink([false, true]).show_viewport(
            ui,
            |ui, viewport| {
                let (rect, resp) = ui.allocate_exact_size(total, Sense::hover());
                let painter = ui.painter();
                let i0 = (viewport.min.x / cell_w).floor().max(0.0) as usize;
                let i1 = ((viewport.max.x / cell_w).ceil() as usize).min(slots);
                let mut hovered = None;
                for i in i0..i1 {
                    let x = rect.min.x + i as f32 * cell_w;
                    painter.text(
                        pos2(x + cell_w * 0.5, rect.min.y),
                        Align2::CENTER_TOP,
                        i.to_string(),
                        small.clone(),
                        visuals.weak_text_color(),
                    );
                    let cell = Rect::from_min_size(pos2(x, rect.min.y + rh), vec2(cell_w, cell_h)).shrink(1.0);
                    if let Some(h) = resp.hover_pos()
                        && cell.contains(h)
                    {
                        hovered = Some(i);
                    }
                    if i < a.len() {
                        let hl = a.highlight_of(i);
                        let fill = hl.map_or(visuals.faint_bg_color, |st| highlight_fill(ui, st));
                        painter.rect_filled(cell, 2.0, fill);
                        painter.rect_stroke(
                            cell,
                            2.0,
                            Stroke::new(1.0, visuals.widgets.noninteractive.bg_stroke.color),
                            StrokeKind::Inside,
                        );
                        let text = a.item_text(i).map(|t| ellipsize(&t, chars)).unwrap_or_default();
                        let color = if hl.is_some() { contrast_text_color(fill) } else { visuals.text_color() };
                        painter.text(cell.center(), Align2::CENTER_CENTER, text, font.clone(), color);
                    } else {
                        painter.rect_stroke(cell, 2.0, Stroke::new(1.0, visuals.weak_text_color()), StrokeKind::Inside);
                    }
                    if let Some(names) = by_index.get(&i) {
                        for (k, name) in names.iter().enumerate() {
                            let y = cell.max.y + 2.0 + k as f32 * rh;
                            painter.text(
                                pos2(cell.center().x, y),
                                Align2::CENTER_TOP,
                                format!("^{name}"),
                                small.clone(),
                                style_color(name),
                            );
                        }
                    }
                }
                if let Some(i) = hovered {
                    let value = a.get(i).map(|v| v.to_string()).unwrap_or_else(|| "(past end)".into());
                    let hl = a.highlight_of(i).map(str::to_string);
                    let ptrs = a.pointers_at(i).join(", ");
                    resp.on_hover_ui_at_pointer(|ui| {
                        ui.monospace(format!("[{i}] = {value}"));
                        if let Some(st) = hl {
                            ui.colored_label(style_color(&st), format!("highlight: {st}"));
                        }
                        if !ptrs.is_empty() {
                            ui.monospace(format!("pointers: {ptrs}"));
                        }
                    });
                }
            },
        );
    }
}

// -------------------------------------------------------------------------------------- map

/// `map`: a striped two-column grid, highlighted rows filled with their style color.
#[derive(Default)]
pub struct MapRenderer;

impl EguiRenderer for MapRenderer {
    fn kind(&self) -> &'static str {
        kinds::MAP
    }
    fn ui(&self, state: &dyn ViewState, ui: &mut Ui, ctx: &mut EguiCtx) {
        let m = downcast_or_return!(state, MapState, ui);
        if m.is_empty() {
            ui.weak("(empty map)");
            return;
        }
        let entries: Vec<(&str, &serde_json::Value)> = m.entries().collect();
        let rh = row_height(ui);
        let id = ("adv-map", ctx.id_salt.clone());
        ScrollArea::vertical().id_salt(&id).auto_shrink([false, false]).show_rows(
            ui,
            rh,
            entries.len(),
            |ui, range| {
                let colors: Vec<Option<Color32>> = entries[range.clone()]
                    .iter()
                    .map(|(k, _)| m.highlight_of(k).map(|st| highlight_fill(ui, st)))
                    .collect();
                let start = range.start;
                egui::Grid::new(&id)
                    .num_columns(2)
                    .start_row(start)
                    .with_row_color(move |row, style| match colors.get(row.wrapping_sub(start)).copied().flatten() {
                        Some(c) => Some(c),
                        None => (row % 2 == 1).then_some(style.visuals.faint_bg_color),
                    })
                    .show(ui, |ui| {
                        for (k, v) in &entries[range] {
                            let hl = m.highlight_of(k);
                            let color = hl.map(|st| contrast_text_color(highlight_fill(ui, st)));
                            let mut key = RichText::new(*k).monospace().strong();
                            let mut val = RichText::new(display_value(v)).monospace();
                            if let Some(c) = color {
                                key = key.color(c);
                                val = val.color(c);
                            }
                            ui.label(key);
                            ui.add(Label::new(val).wrap_mode(TextWrapMode::Truncate));
                            ui.end_row();
                        }
                    });
            },
        );
    }
}

// ------------------------------------------------------------------------------------- tree

/// `tree`: an indented list with collapse toggles (click a row with children).
#[derive(Default)]
pub struct TreeRenderer;

impl EguiRenderer for TreeRenderer {
    fn kind(&self) -> &'static str {
        kinds::TREE
    }
    fn ui(&self, state: &dyn ViewState, ui: &mut Ui, ctx: &mut EguiCtx) {
        let t = downcast_or_return!(state, TreeState, ui);
        if t.is_empty() {
            ui.weak("(empty tree)");
            return;
        }
        let collapsed_id = ui.make_persistent_id(("adv-tree-collapsed", &ctx.id_salt));
        let mut collapsed: HashSet<String> = ui.data(|d| d.get_temp(collapsed_id)).unwrap_or_default();
        let rows = visible_tree_rows(t, &collapsed);
        let rh = row_height(ui) + 2.0;
        let font = mono(ui);
        let cw = char_width(ui);
        let mut toggled: Option<String> = None;
        let visuals = ui.visuals().clone();
        ScrollArea::both().id_salt(("adv-tree", &ctx.id_salt)).auto_shrink([false, false]).show_rows(
            ui,
            rh,
            rows.len(),
            |ui, range| {
                let width = ui.available_width().max(100.0);
                for &(depth, id) in &rows[range] {
                    let label = t.label(id).unwrap_or(id);
                    let w = width.max((depth * 2 + 4 + label.chars().count()) as f32 * cw);
                    let (rect, resp) = ui.allocate_exact_size(vec2(w, rh), Sense::click());
                    let hl = t.highlight_of(id);
                    let painter = ui.painter();
                    let mut text_color = visuals.text_color();
                    if let Some(st) = hl {
                        let fill = highlight_fill(ui, st);
                        painter.rect_filled(rect, 2.0, fill);
                        text_color = contrast_text_color(fill);
                    } else if resp.hovered() {
                        painter.rect_filled(rect, 2.0, visuals.faint_bg_color);
                    }
                    let x = rect.min.x + depth as f32 * cw * 2.0;
                    let has_children = !t.children(id).is_empty();
                    let marker = if !has_children {
                        "  "
                    } else if collapsed.contains(id) {
                        "▸ "
                    } else {
                        "▾ "
                    };
                    painter.text(
                        pos2(x, rect.center().y),
                        Align2::LEFT_CENTER,
                        format!("{marker}{label}"),
                        font.clone(),
                        text_color,
                    );
                    if has_children && resp.clicked() {
                        toggled = Some(id.to_string());
                    }
                    if label != id || hl.is_some() {
                        let hl = hl.map(str::to_string);
                        let n_children = t.children(id).len();
                        resp.on_hover_ui(|ui| {
                            ui.monospace(format!("id: {id}"));
                            ui.monospace(format!("children: {n_children}"));
                            if let Some(st) = hl {
                                ui.colored_label(style_color(&st), format!("highlight: {st}"));
                            }
                        });
                    }
                }
            },
        );
        if let Some(id) = toggled {
            if !collapsed.remove(&id) {
                collapsed.insert(id);
            }
            ui.data_mut(|d| d.insert_temp(collapsed_id, collapsed));
        }
    }
}

/// `(depth, id)` of the rows shown: DFS pre-order, skipping descendants of collapsed nodes.
pub fn visible_tree_rows<'a>(t: &'a TreeState, collapsed: &HashSet<String>) -> Vec<(usize, &'a str)> {
    let mut out = Vec::new();
    let mut skip_below: Option<usize> = None;
    for (depth, node) in t.walk() {
        if let Some(d) = skip_below {
            if depth > d {
                continue;
            }
            skip_below = None;
        }
        out.push((depth, node.id.as_str()));
        if collapsed.contains(&node.id) {
            skip_below = Some(depth);
        }
    }
    out
}

// ------------------------------------------------------------------------------------- code

/// `code`: numbered monospace listing; the pc row is marked and kept in view; annotations on the
/// right.
#[derive(Default)]
pub struct CodeRenderer;

#[derive(Clone, Copy, Default)]
struct CodeScroll {
    pc: Option<usize>,
    offset: f32,
    view_h: f32,
}

/// Scroll offset that brings row `row` into a `view_h`-high viewport currently at `offset`, or
/// `None` if it is already fully visible. Puts the row about a third of the way down.
pub fn scroll_into_view(row: usize, row_h: f32, offset: f32, view_h: f32) -> Option<f32> {
    let top = row as f32 * row_h;
    if top >= offset && top + row_h <= offset + view_h { None } else { Some((top - view_h / 3.0).max(0.0)) }
}

impl EguiRenderer for CodeRenderer {
    fn kind(&self) -> &'static str {
        kinds::CODE
    }
    fn ui(&self, state: &dyn ViewState, ui: &mut Ui, ctx: &mut EguiCtx) {
        let c = downcast_or_return!(state, CodeState, ui);
        if c.is_empty() {
            ui.weak("(empty listing)");
            return;
        }
        let font = mono(ui);
        let cw = char_width(ui);
        let rh = row_height(ui);
        let row_total = rh + ui.spacing().item_spacing.y;
        let digits = c.len().to_string().len();
        let gutter = (digits + 3) as f32 * cw;
        let longest = c.lines().iter().take(5000).map(|l| l.chars().count()).max().unwrap_or(0);
        let ann_w = c.annotations().map(|(_, a)| a.chars().count()).max().unwrap_or(0);
        let scroll_id = ui.make_persistent_id(("adv-code-scroll", &ctx.id_salt));
        let prev: CodeScroll = ui.data(|d| d.get_temp(scroll_id)).unwrap_or_default();
        let mut area = ScrollArea::both().id_salt(("adv-code", &ctx.id_salt)).auto_shrink([false, false]);
        if let Some(pc) = c.pc()
            && prev.pc != Some(pc)
            && let Some(off) = scroll_into_view(
                pc,
                row_total,
                prev.offset,
                if prev.view_h > 0.0 { prev.view_h } else { ui.available_height() },
            )
        {
            area = area.vertical_scroll_offset(off);
        }
        let visuals = ui.visuals().clone();
        let out = area.show_rows(ui, rh, c.len(), |ui, range| {
            let width = ui.available_width().max(gutter + (longest + ann_w + 4) as f32 * cw);
            for i in range {
                let (rect, resp) = ui.allocate_exact_size(vec2(width, rh), Sense::hover());
                let painter = ui.painter();
                let is_pc = c.pc() == Some(i);
                let mut text_color = visuals.text_color();
                if let Some(st) = c.highlight_of(i) {
                    let fill = highlight_fill(ui, st);
                    painter.rect_filled(rect, 0.0, fill);
                    text_color = contrast_text_color(fill);
                }
                if is_pc {
                    let pc_color = style_color(adv_protocol::views::styles::CURRENT);
                    if c.highlight_of(i).is_none() {
                        painter.rect_filled(rect, 0.0, pc_color.gamma_multiply(0.25));
                    }
                    painter.rect_stroke(rect, 0.0, Stroke::new(1.0, pc_color), StrokeKind::Inside);
                }
                let y = rect.center().y;
                let num = format!("{}{:>digits$} ", if is_pc { "▶" } else { " " }, i);
                painter.text(
                    pos2(rect.min.x, y),
                    Align2::LEFT_CENTER,
                    num,
                    font.clone(),
                    if is_pc { text_color } else { visuals.weak_text_color() },
                );
                painter.text(
                    pos2(rect.min.x + gutter, y),
                    Align2::LEFT_CENTER,
                    c.line(i).unwrap_or(""),
                    font.clone(),
                    text_color,
                );
                if let Some(a) = c.annotation(i) {
                    let ann_x =
                        (rect.min.x + gutter + (longest + 2) as f32 * cw).max(rect.max.x - ann_w as f32 * cw - 4.0);
                    painter.text(
                        pos2(ann_x, y),
                        Align2::LEFT_CENTER,
                        format!("; {a}"),
                        font.clone(),
                        visuals.weak_text_color(),
                    );
                    let a = a.to_string();
                    resp.on_hover_text(a);
                }
            }
        });
        let next = CodeScroll { pc: c.pc(), offset: out.state.clamped_offset().y, view_h: out.inner_rect.height() };
        ui.data_mut(|d| d.insert_temp(scroll_id, next));
    }
}

// ----------------------------------------------------------------------------------- memory

/// `memory`: a table of `row_width` cells per row with an address column; dec/hex toggle;
/// pointers outlined and listed.
#[derive(Default)]
pub struct MemoryRenderer;

/// Format `v` in radix 2, 8, 10 or 16 (negative values get a leading `-`).
pub fn format_radix(v: i64, radix: u32) -> String {
    let (neg, m) = (v < 0, v.unsigned_abs());
    let s = match radix {
        2 => format!("{m:b}"),
        8 => format!("{m:o}"),
        16 => format!("{m:x}"),
        _ => m.to_string(),
    };
    if neg { format!("-{s}") } else { s }
}

impl EguiRenderer for MemoryRenderer {
    fn kind(&self) -> &'static str {
        kinds::MEMORY
    }
    fn ui(&self, state: &dyn ViewState, ui: &mut Ui, ctx: &mut EguiCtx) {
        let m = downcast_or_return!(state, MemoryState, ui);
        let radix_id = ui.make_persistent_id(("adv-mem-radix", &ctx.id_salt));
        let mut radix: u32 = ui.data(|d| d.get_temp(radix_id)).unwrap_or(m.radix());
        ui.horizontal(|ui| {
            let mut options = vec![m.radix()];
            for r in [10, 16] {
                if !options.contains(&r) {
                    options.push(r);
                }
            }
            for r in options {
                let name = match r {
                    2 => "bin",
                    8 => "oct",
                    16 => "hex",
                    _ => "dec",
                };
                ui.selectable_value(&mut radix, r, name);
            }
            let ptrs: Vec<String> = m.pointers().map(|(n, a)| format!("{n}={}", format_radix(a, radix))).collect();
            if !ptrs.is_empty() {
                ui.separator();
                ui.monospace(ptrs.join("  "));
            }
        });
        ui.data_mut(|d| d.insert_temp(radix_id, radix));
        if m.is_empty() {
            ui.weak("(empty memory)");
            return;
        }
        let rw = m.row_width().max(1);
        let rows = m.len().div_ceil(rw);
        let font = mono(ui);
        let cw = char_width(ui);
        let rh = row_height(ui) + 2.0;
        let chars = m.cells().iter().take(4096).map(|&v| format_radix(v, radix).len()).max().unwrap_or(1).max(2);
        let cell_w = chars as f32 * cw + 8.0;
        let addr_chars = format_radix(m.end().max(m.base().abs()), radix).len() + 1;
        let addr_w = addr_chars as f32 * cw + 8.0;
        let visuals = ui.visuals().clone();
        ScrollArea::both().id_salt(("adv-mem", &ctx.id_salt)).auto_shrink([false, false]).show_rows(
            ui,
            rh,
            rows,
            |ui, range| {
                for r in range {
                    let (rect, resp) = ui.allocate_exact_size(vec2(addr_w + rw as f32 * cell_w, rh), Sense::hover());
                    let painter = ui.painter();
                    if r % 2 == 1 {
                        painter.rect_filled(rect, 0.0, visuals.faint_bg_color);
                    }
                    let row_addr = m.base() + (r * rw) as i64;
                    painter.text(
                        pos2(rect.min.x, rect.center().y),
                        Align2::LEFT_CENTER,
                        format_radix(row_addr, radix),
                        font.clone(),
                        visuals.weak_text_color(),
                    );
                    let mut hover: Option<i64> = None;
                    for k in 0..rw {
                        let addr = row_addr + k as i64;
                        let Some(v) = m.get(addr) else { break };
                        let cell = Rect::from_min_size(
                            pos2(rect.min.x + addr_w + k as f32 * cell_w, rect.min.y),
                            vec2(cell_w, rh),
                        )
                        .shrink(1.0);
                        let mut color = visuals.text_color();
                        if let Some(st) = m.highlight_of(addr) {
                            let fill = highlight_fill(ui, st);
                            painter.rect_filled(cell, 2.0, fill);
                            color = contrast_text_color(fill);
                        }
                        let ptrs = m.pointers_at(addr);
                        if let Some(p) = ptrs.first() {
                            painter.rect_stroke(cell, 2.0, Stroke::new(1.5, style_color(p)), StrokeKind::Inside);
                        }
                        painter.text(
                            pos2(cell.max.x - 4.0, cell.center().y),
                            Align2::RIGHT_CENTER,
                            format_radix(v, radix),
                            font.clone(),
                            color,
                        );
                        if resp.hover_pos().is_some_and(|h| cell.contains(h)) {
                            hover = Some(addr);
                        }
                    }
                    if let Some(addr) = hover {
                        let v = m.get(addr).unwrap_or(0);
                        let hl = m.highlight_of(addr).map(str::to_string);
                        let ptrs = m.pointers_at(addr).join(", ");
                        resp.on_hover_ui_at_pointer(|ui| {
                            ui.monospace(format!("[{addr}] = {v} (0x{})", format_radix(v, 16)));
                            if let Some(st) = hl {
                                ui.colored_label(style_color(&st), format!("highlight: {st}"));
                            }
                            if !ptrs.is_empty() {
                                ui.monospace(format!("pointers: {ptrs}"));
                            }
                        });
                    }
                }
            },
        );
    }
}

// ----------------------------------------------------------------------------------- series

/// `series`: a painter line plot (one color per series name via [`style_color`]), legend, and a
/// hover read-out.
#[derive(Default)]
pub struct SeriesRenderer;

/// Points of `ys` mapped into `plot`, decimated to at most ~2 points per horizontal pixel
/// (min and max of each bucket, in index order). Non-finite values break the line, so the result
/// is a list of polylines.
pub fn series_polylines(ys: &[f64], n_max: usize, y_range: (f64, f64), plot: Rect) -> Vec<Vec<Pos2>> {
    let (lo, hi) = y_range;
    let span = if hi > lo { hi - lo } else { 1.0 };
    let denom = (n_max.max(2) - 1) as f32;
    let map = |i: usize, v: f64| {
        let x = plot.min.x + plot.width() * i as f32 / denom;
        let y = plot.max.y - plot.height() * ((v - lo) / span) as f32;
        pos2(x, y)
    };
    let mut lines: Vec<Vec<Pos2>> = vec![];
    let mut cur: Vec<Pos2> = vec![];
    let bucket = (ys.len() as f32 / plot.width().max(1.0)).ceil().max(1.0) as usize;
    let flush = |cur: &mut Vec<Pos2>, lines: &mut Vec<Vec<Pos2>>| {
        if !cur.is_empty() {
            lines.push(std::mem::take(cur));
        }
    };
    if bucket <= 2 {
        for (i, &v) in ys.iter().enumerate() {
            if v.is_finite() {
                cur.push(map(i, v));
            } else {
                flush(&mut cur, &mut lines);
            }
        }
    } else {
        for (b, chunk) in ys.chunks(bucket).enumerate() {
            let base = b * bucket;
            let mut mn: Option<(usize, f64)> = None;
            let mut mx: Option<(usize, f64)> = None;
            for (k, &v) in chunk.iter().enumerate() {
                if !v.is_finite() {
                    continue;
                }
                if mn.is_none_or(|(_, m)| v < m) {
                    mn = Some((base + k, v));
                }
                if mx.is_none_or(|(_, m)| v > m) {
                    mx = Some((base + k, v));
                }
            }
            match (mn, mx) {
                (Some(a), Some(b)) => {
                    let (first, second) = if a.0 <= b.0 { (a, b) } else { (b, a) };
                    cur.push(map(first.0, first.1));
                    if second.0 != first.0 {
                        cur.push(map(second.0, second.1));
                    }
                }
                _ => flush(&mut cur, &mut lines),
            }
        }
    }
    flush(&mut cur, &mut lines);
    lines
}

fn fmt_num(v: f64) -> String {
    if v.fract() == 0.0 && v.abs() < 1e15 { format!("{v:.0}") } else { format!("{v:.4}") }
}

impl EguiRenderer for SeriesRenderer {
    fn kind(&self) -> &'static str {
        kinds::SERIES
    }
    fn ui(&self, state: &dyn ViewState, ui: &mut Ui, _ctx: &mut EguiCtx) {
        let s = downcast_or_return!(state, SeriesState, ui);
        let size = canvas_size(ui, 220.0);
        let (resp, painter) = ui.allocate_painter(size, Sense::hover());
        let rect = resp.rect;
        let visuals = ui.visuals().clone();
        painter.rect_filled(rect, 0.0, visuals.extreme_bg_color);
        let Some((lo, hi)) = s.y_range() else {
            painter.text(
                rect.center(),
                Align2::CENTER_CENTER,
                "(no data)",
                FontId::proportional(12.0),
                visuals.weak_text_color(),
            );
            return;
        };
        let (lo, hi) = if hi > lo { (lo, hi) } else { (lo - 1.0, hi + 1.0) };
        let small = FontId::monospace(10.0);
        let label_w = 8.0 * 7.0;
        let plot = Rect::from_min_max(rect.min + vec2(label_w, 8.0), rect.max - vec2(8.0, 16.0));
        if plot.width() < 8.0 || plot.height() < 8.0 {
            return;
        }
        let axis = Stroke::new(1.0, visuals.weak_text_color());
        painter.rect_stroke(plot, 0.0, axis, StrokeKind::Outside);
        painter.text(
            pos2(plot.min.x - 4.0, plot.min.y),
            Align2::RIGHT_TOP,
            fmt_num(hi),
            small.clone(),
            visuals.weak_text_color(),
        );
        painter.text(
            pos2(plot.min.x - 4.0, plot.max.y),
            Align2::RIGHT_BOTTOM,
            fmt_num(lo),
            small.clone(),
            visuals.weak_text_color(),
        );
        let n_max = s.max_len();
        painter.text(
            pos2(plot.min.x, plot.max.y + 2.0),
            Align2::LEFT_TOP,
            "0",
            small.clone(),
            visuals.weak_text_color(),
        );
        painter.text(
            pos2(plot.max.x, plot.max.y + 2.0),
            Align2::RIGHT_TOP,
            n_max.saturating_sub(1).to_string(),
            small.clone(),
            visuals.weak_text_color(),
        );
        if lo < 0.0 && hi > 0.0 {
            let y = plot.max.y - plot.height() * (-lo / (hi - lo)) as f32;
            painter.hline(plot.x_range(), y, Stroke::new(0.5, visuals.weak_text_color()));
        }
        let plot_painter = painter.with_clip_rect(plot.expand(1.0));
        for (name, ys) in s.iter() {
            let stroke = Stroke::new(1.5, style_color(name));
            for line in series_polylines(ys, n_max, (lo, hi), plot) {
                if line.len() == 1 {
                    plot_painter.circle_filled(line[0], 1.5, stroke.color);
                } else {
                    plot_painter.line(line, stroke);
                }
            }
        }
        // Legend.
        let mut y = plot.min.y + 4.0;
        for (name, ys) in s.iter() {
            let c = style_color(name);
            painter.rect_filled(Rect::from_min_size(pos2(plot.min.x + 6.0, y + 2.0), Vec2::splat(8.0)), 1.0, c);
            let last = ys.last().map_or(String::new(), |v| format!(" = {}", fmt_num(*v)));
            painter.text(
                pos2(plot.min.x + 18.0, y),
                Align2::LEFT_TOP,
                format!("{name}{last}"),
                small.clone(),
                visuals.text_color(),
            );
            y += 13.0;
        }
        // Hover read-out.
        if let Some(p) = resp.hover_pos()
            && plot.contains(p)
            && n_max > 0
        {
            let i = (((p.x - plot.min.x) / plot.width()) * (n_max.max(2) - 1) as f32).round().max(0.0) as usize;
            let i = i.min(n_max - 1);
            let x = plot.min.x + plot.width() * i as f32 / (n_max.max(2) - 1) as f32;
            painter.vline(x, plot.y_range(), Stroke::new(1.0, visuals.weak_text_color()));
            let vals: Vec<(String, Option<f64>)> =
                s.iter().map(|(n, ys)| (n.to_string(), ys.get(i).copied())).collect();
            resp.on_hover_ui_at_pointer(|ui| {
                ui.monospace(format!("index {i}"));
                for (n, v) in vals {
                    ui.colored_label(style_color(&n), format!("{n}: {}", v.map_or("-".into(), fmt_num)));
                }
            });
        }
    }
}
