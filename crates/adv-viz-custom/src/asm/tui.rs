//! ratatui renderer for `asm` (feature `tui`).

use super::protocol::KIND;
use super::state::AsmState;
use super::{HEAT_STYLES, MODIFIED_STYLE};
use adv_viz::ViewState;
use adv_viz_tui::kinds::follow_offset;
use adv_viz_tui::util::{clamp_scroll, digits, dim, draw_spans, draw_str, fill_style, notice, str_width};
use adv_viz_tui::{TuiCtx, TuiRenderer, highlight_style, style_color};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::Span;

/// Below this width the registers and status collapse into two lines under the listing.
pub const THREE_COLUMN_MIN_WIDTH: u16 = 48;

/// Shade characters for the hotness gutter, from cold (never run) to hottest.
pub const HEAT_CHARS: [char; 5] = [' ', '░', '▒', '▓', '█'];

/// Hotness level 0..=4 for a heat in `0.0..=1.0` (0 only for lines that never ran).
pub fn heat_level(count: u64, heat: f32) -> usize {
    if count == 0 { 0 } else { ((heat * 4.0).ceil() as usize).clamp(1, 4) }
}

/// `asm`: a three-column layout: listing │ registers │ status/output.
///
/// **Listing** columns: hotness shade (`░▒▓█`, log-scaled execution count) · `▶` pc marker ·
/// jump-arrow gutter (2 columns, only when `props.arrows`) · line number · `~` for modified
/// lines · text. A modified line is drawn in [`MODIFIED_STYLE`] italic as
/// `~ new  (was: old)`; the line edited since the last step is also underlined. A `mark`ed line
/// gets its style's background across the listing. The arrow goes from the pc line to its
/// static jump target (`┌─`…`│`…`└►`, `↻` for a self-jump, `↯` when the target is outside the
/// program). The listing follows `pc` with the `ctx.auto_scroll` convention of the built-in
/// `code` renderer; `scroll.0` scrolls the text horizontally.
///
/// **Registers**: `name value` rows; a value changed in the last step is drawn with the
/// `current` highlight (background) in bold.
///
/// **Status**: `step N`, `pc N`, `running`/`HALTED` (+ reason), `edits N`, then the output
/// values, newest at the bottom (older ones elided with `…` when they don't fit).
///
/// Narrower than [`THREE_COLUMN_MIN_WIDTH`]: the listing takes all but the last two rows, which
/// hold `a=1 b=2 …` and a one-line status.
pub struct AsmTui;

impl TuiRenderer for AsmTui {
    fn kind(&self) -> &'static str {
        KIND
    }

    fn render(&self, state: &dyn ViewState, area: Rect, buf: &mut Buffer, ctx: &mut TuiCtx) {
        let area = area.intersection(buf.area);
        if area.is_empty() {
            return;
        }
        let Some(s) = state.as_any().downcast_ref::<AsmState>() else {
            return notice(buf, area, "(not an asm state)");
        };
        if area.width >= THREE_COLUMN_MIN_WIDTH {
            let name_w = s.registers().iter().map(|r| str_width(&r.name)).max().unwrap_or(3).max(3);
            let val_w = s.registers().iter().map(|r| s.format_value(r.value).len()).max().unwrap_or(5).max(5);
            let quarter = area.width as usize / 4;
            let regs_w = (name_w + 1 + val_w).clamp(9, quarter.max(9)) as u16;
            let out_w = (quarter as u16).clamp(12, 24);
            let list_w = area.width - regs_w - out_w - 2;
            let list = Rect { width: list_w, ..area };
            render_listing(s, list, buf, ctx);
            let sep1 = area.x + list_w;
            let regs = Rect { x: sep1 + 1, width: regs_w, ..area };
            let sep2 = regs.right();
            let status = Rect { x: sep2 + 1, width: out_w, ..area };
            for y in area.y..area.bottom() {
                draw_str(buf, sep1, y, 1, "│", dim());
                draw_str(buf, sep2, y, 1, "│", dim());
            }
            render_registers(s, regs, buf);
            render_status(s, status, buf);
        } else {
            let list_h = area.height.saturating_sub(2).max(1);
            render_listing(s, Rect { height: list_h, ..area }, buf, ctx);
            if area.height >= 3 {
                let y = area.y + list_h;
                let mut spans = vec![];
                for (i, r) in s.registers().iter().enumerate() {
                    if i > 0 {
                        spans.push(Span::raw(" "));
                    }
                    spans.push(Span::styled(format!("{}=", r.name), dim()));
                    spans.push(Span::styled(s.format_value(r.value), value_style(r.changed)));
                }
                draw_spans(buf, area.x, y, area.width, 0, &spans);
                let mut st = format!("step {} pc {}", s.steps(), s.pc());
                if !s.output().is_empty() {
                    st.push_str(&format!(" out {}", s.output_text()));
                }
                let w = draw_str(buf, area.x, y + 1, area.width, &st, dim());
                if s.halted() {
                    draw_str(buf, area.x + w + 1, y + 1, area.width.saturating_sub(w + 1), "HALTED", halted_style());
                }
            }
        }
    }
}

fn value_style(changed: bool) -> Style {
    if changed { highlight_style("current").add_modifier(Modifier::BOLD) } else { Style::new() }
}

fn halted_style() -> Style {
    Style::new().fg(style_color("bad")).add_modifier(Modifier::BOLD)
}

fn render_listing(s: &AsmState, area: Rect, buf: &mut Buffer, ctx: &mut TuiCtx) {
    if area.is_empty() {
        return;
    }
    if s.is_empty() {
        return notice(buf, area, "(no program)");
    }
    let h = area.height as usize;
    let d = digits(s.len().saturating_sub(1));
    let arrows = s.props().arrows;
    let arrow_w = if arrows { 2 } else { 0 };
    // heat, marker, arrows, number + space, `~` + space
    let gutter = 1 + 1 + arrow_w + d + 1 + 2;
    let text_w = (area.width as usize).saturating_sub(gutter);
    let max_text = s.lines().iter().map(line_width).max().unwrap_or(0);
    let max_y = s.len().saturating_sub(h);

    let following = ctx.auto_scroll.is_none_or(|a| a == ctx.scroll);
    clamp_scroll(ctx, max_text.saturating_sub(text_w), max_y);
    if following {
        if let Some(pc) = s.pc_line() {
            let y = follow_offset(pc, ctx.scroll.1 as usize, h).min(max_y);
            ctx.scroll.1 = y.min(u16::MAX as usize) as u16;
        }
        ctx.auto_scroll = Some(ctx.scroll);
    }
    let (sx, sy) = (ctx.scroll.0 as usize, ctx.scroll.1 as usize);

    let pc = s.pc_line();
    let pc_style = Style::new().fg(style_color("current")).add_modifier(Modifier::BOLD);
    let mod_style = Style::new().fg(style_color(MODIFIED_STYLE)).add_modifier(Modifier::ITALIC);
    for (row, line) in s.lines().iter().enumerate().skip(sy).take(h) {
        let py = area.y + (row - sy) as u16;
        let mark = line.mark();
        let base = mark.map_or(Style::new(), highlight_style);
        if mark.is_some() {
            fill_style(buf, area.x, py, area.width, base);
        }
        let mut x = area.x;
        // hotness
        let lvl = heat_level(s.exec_count(row), s.hotness(row));
        let heat_style = base.fg(style_color(HEAT_STYLES[lvl]));
        draw_str(buf, x, py, 1, &HEAT_CHARS[lvl].to_string(), heat_style);
        x += 1;
        // pc marker
        let is_pc = pc == Some(row);
        draw_str(buf, x, py, 1, if is_pc { "▶" } else { " " }, if is_pc { base.patch(pc_style) } else { base });
        x += 1 + arrow_w as u16;
        // number
        draw_str(buf, x, py, (d + 1) as u16, &format!("{row:>d$} "), if mark.is_some() { base } else { dim() });
        x += (d + 1) as u16;
        // text
        let modified = line.is_modified();
        let mut text_style = if modified { base.patch(mod_style) } else { base };
        if is_pc {
            text_style = text_style.add_modifier(Modifier::BOLD);
        }
        if s.last_edit() == Some(row) {
            text_style = text_style.add_modifier(Modifier::UNDERLINED);
        }
        draw_str(buf, x, py, 2, if modified { "~ " } else { "  " }, if modified { text_style } else { base });
        x += 2;
        if text_w > 0 {
            let mut spans = vec![Span::styled(line.text(), text_style)];
            if modified {
                spans.push(Span::styled(
                    format!("  (was: {})", line.original()),
                    if mark.is_some() { base } else { dim() },
                ));
            }
            draw_spans(buf, x, py, text_w as u16, sx, &spans);
        }
    }
    if arrows && let Some(p) = pc {
        draw_arrow(s, p, area, buf, sy, area.x + 2);
    }
}

fn line_width(l: &super::AsmLine) -> usize {
    let w = str_width(l.text());
    if l.is_modified() { w + 9 + str_width(l.original()) } else { w }
}

/// Draw the arrow from `pc` to its jump target in the 2-column gutter at `gx`.
fn draw_arrow(s: &AsmState, pc: usize, area: Rect, buf: &mut Buffer, sy: usize, gx: u16) {
    let Some(target) = s.jump_target(pc) else { return };
    let h = area.height as usize;
    let visible = |r: usize| r >= sy && r < sy + h;
    let st = Style::new().fg(style_color("current")).add_modifier(Modifier::BOLD);
    let put = |buf: &mut Buffer, r: usize, s: &str| {
        if visible(r) {
            draw_str(buf, gx, area.y + (r - sy) as u16, 2, s, st);
        }
    };
    let in_range = usize::try_from(target).ok().filter(|&t| t < s.len());
    match in_range {
        None => put(buf, pc, "↯ "),
        Some(t) if t == pc => put(buf, pc, "↻ "),
        Some(t) => {
            let down = t > pc;
            let (lo, hi) = if down { (pc, t) } else { (t, pc) };
            for r in lo..=hi {
                if !visible(r) {
                    continue;
                }
                let at_edge_top = r == sy && r != lo;
                let at_edge_bottom = r == sy + h - 1 && r != hi;
                let sym = if r == pc {
                    if down { "┌─" } else { "└─" }
                } else if r == t {
                    if down { "└►" } else { "┌►" }
                } else if at_edge_bottom {
                    "│↓"
                } else if at_edge_top {
                    "│↑"
                } else {
                    "│ "
                };
                put(buf, r, sym);
            }
        }
    }
}

fn render_registers(s: &AsmState, area: Rect, buf: &mut Buffer) {
    if area.is_empty() {
        return;
    }
    draw_str(buf, area.x, area.y, area.width, "registers", dim().add_modifier(Modifier::ITALIC));
    if s.registers().is_empty() {
        if area.height > 1 {
            draw_str(buf, area.x, area.y + 1, area.width, "(none)", dim());
        }
        return;
    }
    let name_w = s.registers().iter().map(|r| str_width(&r.name)).max().unwrap_or(1) as u16;
    for (i, r) in s.registers().iter().enumerate().take(area.height.saturating_sub(1) as usize) {
        let y = area.y + 1 + i as u16;
        draw_str(buf, area.x, y, name_w.min(area.width), &r.name, Style::new().add_modifier(Modifier::BOLD));
        let v = s.format_value(r.value);
        let vw = str_width(&v) as u16;
        let avail = area.width.saturating_sub(name_w + 1);
        if avail == 0 {
            continue;
        }
        let vx = area.right() - vw.min(avail);
        draw_str(buf, vx, y, vw.min(avail), &v, value_style(r.changed));
    }
}

fn render_status(s: &AsmState, area: Rect, buf: &mut Buffer) {
    if area.is_empty() {
        return;
    }
    let mut rows: Vec<(String, Style)> =
        vec![(format!("step {}", s.steps()), Style::new()), (format!("pc {}", s.pc()), Style::new())];
    if s.halted() {
        rows.push(("HALTED".into(), halted_style()));
        if let Some(r) = s.halt_reason() {
            rows.push((r.to_string(), dim()));
        }
    } else {
        rows.push(("running".into(), Style::new().fg(style_color("good"))));
    }
    if s.modified_count() > 0 {
        rows.push((format!("edits {}", s.modified_count()), Style::new().fg(style_color(MODIFIED_STYLE))));
    }
    if !s.output().is_empty() {
        rows.push((format!("out ({})", s.output().len()), dim().add_modifier(Modifier::ITALIC)));
    }
    let h = area.height as usize;
    let fixed = rows.len().min(h);
    for (i, (t, st)) in rows.iter().take(fixed).enumerate() {
        draw_str(buf, area.x, area.y + i as u16, area.width, t, *st);
    }
    let room = h - fixed;
    let out = s.output();
    if room == 0 || out.is_empty() {
        return;
    }
    let (elided, shown) = if out.len() > room { (true, &out[out.len() - (room - 1)..]) } else { (false, out) };
    let mut y = area.y + fixed as u16;
    if elided {
        draw_str(buf, area.x, y, area.width, "…", dim());
        y += 1;
    }
    for v in shown {
        draw_str(buf, area.x, y, area.width, &s.format_json(v), Style::new());
        y += 1;
    }
}
