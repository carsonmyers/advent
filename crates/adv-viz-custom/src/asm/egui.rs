//! egui renderer for `asm` (feature `egui`).

use super::protocol::KIND;
use super::state::AsmState;
use super::{HEAT_STYLES, MODIFIED_STYLE};
use adv_viz::ViewState;
use adv_viz_egui::simple::scroll_into_view;
use adv_viz_egui::style::blend;
use adv_viz_egui::{EguiCtx, EguiRenderer, style_color};
use egui::epaint::CubicBezierShape;
use egui::{
    Align, Align2, Color32, FontId, Layout, Pos2, RichText, ScrollArea, Sense, Shape, Stroke, StrokeKind, TextStyle,
    Ui, pos2, vec2,
};

/// Width of the side panel (registers, status, output), in points.
pub const SIDE_WIDTH: f32 = 190.0;
/// Width of the jump-arrow gutter, in points.
pub const ARROW_GUTTER: f32 = 30.0;
/// Width of the per-row hotness strip and of the overview bar, in points.
pub const HEAT_WIDTH: f32 = 6.0;
/// Static arrows (other than the pc's) are only drawn for programs up to this many lines.
pub const MAX_STATIC_ARROWS_LINES: usize = 5000;

/// The hover text of a listing row: line number and text, execution count, the original text
/// of a modified line, the jump target and the mark.
pub fn tooltip_text(s: &AsmState, line: usize) -> String {
    let Some(l) = s.line(line) else { return String::new() };
    let mut t = format!(
        "line {line}: {}\nexecuted {} time{}",
        l.text(),
        s.exec_count(line),
        if s.exec_count(line) == 1 { "" } else { "s" }
    );
    if l.is_modified() {
        t.push_str(&format!("\noriginal: {} (edited {}×)", l.original(), l.edits()));
    }
    if let Some(j) = s.jump_target(line) {
        t.push_str(&format!("\njump → {j}"));
        if usize::try_from(j).ok().is_none_or(|j| j >= s.len()) {
            t.push_str(" (outside the program)");
        }
    }
    if let Some(m) = l.mark() {
        t.push_str(&format!("\nmark: {m}"));
    }
    t
}

/// Heat color: the hotness style for the level, blended over `bg` by `heat`.
pub fn heat_color(bg: Color32, count: u64, heat: f32) -> Color32 {
    if count == 0 {
        return bg;
    }
    let lvl = ((heat * 4.0).ceil() as usize).clamp(1, 4);
    blend(bg, style_color(HEAT_STYLES[lvl]), 0.35 + 0.65 * heat)
}

#[derive(Clone, Copy, Default)]
struct Follow {
    pc: Option<usize>,
    offset: f32,
    view_h: f32,
}

/// `asm`: listing (hotness strip, painter-drawn jump curves in a gutter, `▶` pc, modified lines
/// as `~ new  (was: old)`, hover tooltips) with a hotness overview bar, and a side panel with the
/// registers (changed ones highlighted), the status and the output. The listing scrolls to the
/// pc when it changes and is off screen.
pub struct AsmEgui;

impl EguiRenderer for AsmEgui {
    fn kind(&self) -> &'static str {
        KIND
    }

    fn ui(&self, state: &dyn ViewState, ui: &mut Ui, ctx: &mut EguiCtx) {
        let Some(s) = state.as_any().downcast_ref::<AsmState>() else {
            ui.weak("asm: unexpected state type");
            return;
        };
        let mut avail = ui.available_size();
        if !avail.y.is_finite() || avail.y > 10_000.0 {
            avail.y = 400.0;
        }
        if !avail.x.is_finite() || avail.x > 10_000.0 {
            avail.x = 800.0;
        }
        let side = SIDE_WIDTH.min(avail.x * 0.4);
        let list_w = (avail.x - side - 8.0).max(60.0);
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(vec2(list_w, avail.y), Layout::left_to_right(Align::Min), |ui| {
                listing(s, ui, ctx, vec2(list_w, avail.y));
            });
            ui.separator();
            ui.allocate_ui_with_layout(vec2(side, avail.y), Layout::top_down(Align::Min), |ui| {
                side_panel(s, ui, ctx);
            });
        });
    }
}

fn mono(ui: &Ui) -> FontId {
    TextStyle::Monospace.resolve(ui.style())
}

fn listing(s: &AsmState, ui: &mut Ui, ctx: &EguiCtx, size: egui::Vec2) {
    if s.is_empty() {
        ui.weak("(no program)");
        return;
    }
    let font = mono(ui);
    let cw = ui.painter().layout_no_wrap("0".into(), font.clone(), Color32::WHITE).size().x.max(1.0);
    let rh = ui.text_style_height(&TextStyle::Monospace).max(1.0);
    let row_total = rh + ui.spacing().item_spacing.y;
    let digits = s.len().saturating_sub(1).to_string().len();
    let arrows = s.props().arrows;
    let gutter_arrow = if arrows { ARROW_GUTTER } else { 0.0 };
    let num_x = HEAT_WIDTH + 2.0 + gutter_arrow;
    let text_x = num_x + (digits + 4) as f32 * cw;
    let longest = s
        .lines()
        .iter()
        .take(5000)
        .map(|l| l.text().chars().count() + if l.is_modified() { 9 + l.original().chars().count() } else { 0 })
        .max()
        .unwrap_or(0);

    let follow_id = ui.make_persistent_id(("adv-asm-follow", &ctx.id_salt));
    let prev: Follow = ui.data(|d| d.get_temp(follow_id)).unwrap_or_default();
    let scroll_w = (size.x - HEAT_WIDTH - 4.0).max(40.0);
    let mut area = ScrollArea::both()
        .id_salt(("adv-asm", &ctx.id_salt))
        .auto_shrink([false, false])
        .max_width(scroll_w)
        .max_height(size.y);
    if let Some(pc) = s.pc_line()
        && prev.pc != Some(pc)
        && let Some(off) =
            scroll_into_view(pc, row_total, prev.offset, if prev.view_h > 0.0 { prev.view_h } else { size.y })
    {
        area = area.vertical_scroll_offset(off);
    }
    let visuals = ui.visuals().clone();
    let bg = visuals.extreme_bg_color;
    let pc_color = style_color("current");
    let mod_color = style_color(MODIFIED_STYLE);
    let out = area.show_rows(ui, rh, s.len(), |ui, range| {
        // The scroll area inherits the caller's left-to-right layout; rows must stack vertically
        // (otherwise every row after the first is placed off to the right).
        ui.with_layout(Layout::top_down(Align::Min), |ui| {
            let width = ui.available_width().max(text_x + (longest + 4) as f32 * cw);
            let mut first_top: Option<f32> = None;
            let mut left = 0.0;
            for i in range.clone() {
                let (rect, resp) = ui.allocate_exact_size(vec2(width, rh), Sense::hover());
                first_top.get_or_insert(rect.min.y);
                left = rect.min.x;
                let painter = ui.painter();
                let l = &s.lines()[i];
                let is_pc = s.pc_line() == Some(i);
                let mut text_color = visuals.text_color();
                if let Some(m) = l.mark() {
                    let fill = blend(bg, style_color(m), 0.55);
                    painter.rect_filled(rect, 0.0, fill);
                    text_color = adv_viz_egui::contrast_text_color(fill);
                }
                if is_pc {
                    if l.mark().is_none() {
                        painter.rect_filled(rect, 0.0, pc_color.gamma_multiply(0.25));
                    }
                    painter.rect_stroke(rect, 0.0, Stroke::new(1.0, pc_color), StrokeKind::Inside);
                }
                let heat = egui::Rect::from_min_size(rect.min, vec2(HEAT_WIDTH, rh));
                painter.rect_filled(heat, 1.0, heat_color(bg, s.exec_count(i), s.hotness(i)));
                let y = rect.center().y;
                let num = format!("{}{:>digits$} ", if is_pc { "▶" } else { " " }, i);
                painter.text(
                    pos2(rect.min.x + num_x, y),
                    Align2::LEFT_CENTER,
                    num,
                    font.clone(),
                    if is_pc { pc_color } else { visuals.weak_text_color() },
                );
                let tx = rect.min.x + text_x;
                if l.is_modified() {
                    painter.text(pos2(tx - 2.0 * cw, y), Align2::LEFT_CENTER, "~", font.clone(), mod_color);
                    let r = painter.text(pos2(tx, y), Align2::LEFT_CENTER, l.text(), font.clone(), mod_color);
                    painter.text(
                        pos2(r.max.x + 2.0 * cw, y),
                        Align2::LEFT_CENTER,
                        format!("(was: {})", l.original()),
                        font.clone(),
                        visuals.weak_text_color(),
                    );
                    if s.last_edit() == Some(i) {
                        painter.line_segment(
                            [pos2(r.min.x, r.max.y), pos2(r.max.x, r.max.y)],
                            Stroke::new(1.0, mod_color),
                        );
                    }
                } else {
                    painter.text(pos2(tx, y), Align2::LEFT_CENTER, l.text(), font.clone(), text_color);
                }
                resp.on_hover_text(tooltip_text(s, i));
            }
            if arrows && let Some(top) = first_top {
                let y_of = |line: usize| top + (line as f32 - range.start as f32) * row_total + rh / 2.0;
                let gx = left + HEAT_WIDTH + 2.0 + gutter_arrow - 2.0;
                let painter = ui.painter();
                let visible = |a: usize, b: usize| a.min(b) < range.end && a.max(b) >= range.start;
                if s.len() <= MAX_STATIC_ARROWS_LINES {
                    for (from, to) in s.jump_targets() {
                        if Some(from) == s.pc_line() {
                            continue;
                        }
                        if let Ok(t) = usize::try_from(to)
                            && t < s.len()
                            && visible(from, t)
                        {
                            draw_curve(
                                painter,
                                gx,
                                y_of(from),
                                y_of(t),
                                gutter_arrow,
                                Stroke::new(1.0, visuals.weak_text_color().gamma_multiply(0.6)),
                            );
                        }
                    }
                }
                if let Some(pc) = s.pc_line()
                    && let Some(to) = s.jump_target(pc)
                {
                    let stroke = Stroke::new(2.0, pc_color);
                    match usize::try_from(to).ok().filter(|&t| t < s.len()) {
                        Some(t) if t == pc => {
                            painter.circle_stroke(pos2(gx - 6.0, y_of(pc)), (rh / 2.0 - 1.0).max(2.0), stroke);
                        }
                        Some(t) => draw_curve(painter, gx, y_of(pc), y_of(t), gutter_arrow, stroke),
                        None => {
                            painter.text(pos2(gx - 4.0, y_of(pc)), Align2::RIGHT_CENTER, "↯", font.clone(), pc_color);
                        }
                    }
                }
            }
        });
    });
    let next = Follow { pc: s.pc_line(), offset: out.state.clamped_offset().y, view_h: out.inner_rect.height() };
    ui.data_mut(|d| d.insert_temp(follow_id, next));
    overview_bar(s, ui, size.y.min(out.inner_rect.height().max(rh)));
}

/// A jump curve in the gutter: leaves the row at `y0` leftwards and enters row `y1` with an
/// arrowhead pointing right at `x`.
fn draw_curve(painter: &egui::Painter, x: f32, y0: f32, y1: f32, gutter: f32, stroke: Stroke) {
    let dist = (y1 - y0).abs();
    let bulge = (6.0 + dist * 0.15).min(gutter - 4.0).max(4.0);
    let pts = [pos2(x, y0), pos2(x - bulge, y0), pos2(x - bulge, y1), pos2(x, y1)];
    painter.add(CubicBezierShape::from_points_stroke(pts, false, Color32::TRANSPARENT, stroke));
    let head = [pos2(x + 1.0, y1), pos2(x - 4.0, y1 - 3.0), pos2(x - 4.0, y1 + 3.0)];
    painter.add(Shape::convex_polygon(head.to_vec(), stroke.color, Stroke::NONE));
}

/// The whole program's heat as a thin vertical bar, with the pc as a tick.
fn overview_bar(s: &AsmState, ui: &mut Ui, h: f32) {
    let (rect, resp) = ui.allocate_exact_size(vec2(HEAT_WIDTH, h.max(1.0)), Sense::hover());
    let painter = ui.painter_at(rect);
    let bg = ui.visuals().extreme_bg_color;
    painter.rect_filled(rect, 0.0, bg);
    let n = s.len();
    if n == 0 {
        return;
    }
    let line_at = |y: f32| (((y - rect.min.y) / rect.height() * n as f32) as usize).min(n - 1);
    if n as f32 <= rect.height() {
        let band = rect.height() / n as f32;
        for i in 0..n {
            let r = egui::Rect::from_min_size(
                pos2(rect.min.x, rect.min.y + i as f32 * band),
                vec2(HEAT_WIDTH, band.max(1.0)),
            );
            painter.rect_filled(r, 0.0, heat_color(bg, s.exec_count(i), s.hotness(i)));
        }
    } else {
        for py in 0..rect.height() as usize {
            let a = line_at(rect.min.y + py as f32);
            let b = line_at(rect.min.y + py as f32 + 1.0).max(a + 1).min(n);
            let hot = (a..b).max_by(|&x, &y| s.exec_count(x).cmp(&s.exec_count(y))).unwrap_or(a);
            let r = egui::Rect::from_min_size(pos2(rect.min.x, rect.min.y + py as f32), vec2(HEAT_WIDTH, 1.0));
            painter.rect_filled(r, 0.0, heat_color(bg, s.exec_count(hot), s.hotness(hot)));
        }
    }
    if let Some(pc) = s.pc_line() {
        let y = rect.min.y + (pc as f32 + 0.5) / n as f32 * rect.height();
        painter.line_segment(
            [Pos2::new(rect.min.x - 2.0, y), Pos2::new(rect.max.x + 2.0, y)],
            Stroke::new(2.0, style_color("current")),
        );
    }
    if let Some(p) = resp.hover_pos() {
        let i = line_at(p.y);
        resp.on_hover_text(format!("line {i}: executed {} times (max {})", s.exec_count(i), s.max_count()));
    }
}

fn side_panel(s: &AsmState, ui: &mut Ui, ctx: &EguiCtx) {
    ui.label(RichText::new("registers").weak().italics());
    if s.registers().is_empty() {
        ui.weak("(none)");
    } else {
        egui::Grid::new(("adv-asm-regs", &ctx.id_salt)).num_columns(2).striped(true).show(ui, |ui| {
            for r in s.registers() {
                ui.label(RichText::new(&r.name).monospace().strong());
                let mut v = RichText::new(s.format_value(r.value)).monospace();
                if r.changed {
                    let c = style_color("current");
                    v = v.background_color(c).color(adv_viz_egui::contrast_text_color(c)).strong();
                }
                ui.label(v);
                ui.end_row();
            }
        });
    }
    ui.separator();
    ui.monospace(format!("step {}   pc {}", s.steps(), s.pc()));
    if s.halted() {
        ui.label(RichText::new("HALTED").strong().color(style_color("bad")));
        if let Some(r) = s.halt_reason() {
            ui.weak(r);
        }
    } else {
        ui.label(RichText::new("running").color(style_color("good")));
    }
    if s.modified_count() > 0 {
        ui.label(RichText::new(format!("{} modified line(s)", s.modified_count())).color(style_color(MODIFIED_STYLE)));
    }
    if !s.output().is_empty() {
        ui.separator();
        ui.label(RichText::new(format!("output ({})", s.output().len())).weak().italics());
        ScrollArea::vertical().id_salt(("adv-asm-out", &ctx.id_salt)).stick_to_bottom(true).show(ui, |ui| {
            ui.monospace(s.output_text());
        });
    }
}
