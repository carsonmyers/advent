use super::downcast;
use crate::util::{clamp_scroll, digits, dim, draw_spans, fill_style, notice, str_width};
use crate::{TuiCtx, TuiRenderer, highlight_style, style_color};
use adv_protocol::views::kinds;
use adv_viz::ViewState;
use adv_viz::primitives::CodeState;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::Span;

/// `code`: `▶ 12 text…        │ annotation`.
///
/// * Column 0 is the `▶` marker on the `pc` line, in the `current` color. The pc line's text
///   is bold.
/// * Next come right-aligned line numbers (dim), then the line text. `scroll.0` scrolls the
///   text horizontally.
/// * A highlighted line gets the style's background across the whole width.
/// * Annotations go in a right-hand column, after a `│`. It is as wide as the longest
///   annotation, capped at a third of the area, and only present when there are annotations.
///
/// **Auto-scroll.** While following (see [`TuiCtx::auto_scroll`]), the view scrolls so `pc`
/// stays at least 2 lines from either edge, re-centring it a third of the way down when it
/// leaves that band. Once the user changes `scroll`, following stops until the caller resets
/// `auto_scroll` to `None`.
pub struct CodeRenderer;

/// The scroll offset that keeps `pc` visible in a window of `h` lines, given the current offset.
pub fn follow_offset(pc: usize, current: usize, h: usize) -> usize {
    if h == 0 {
        return current;
    }
    let margin = 2.min(h.saturating_sub(1) / 2);
    if pc < current + margin || pc + margin >= current + h { pc.saturating_sub(h / 3) } else { current }
}

impl TuiRenderer for CodeRenderer {
    fn kind(&self) -> &'static str {
        kinds::CODE
    }
    fn render(&self, state: &dyn ViewState, area: Rect, buf: &mut Buffer, ctx: &mut TuiCtx) {
        let area = area.intersection(buf.area);
        if area.is_empty() {
            return;
        }
        let Some(c) = downcast!(state, CodeState, area, buf) else { return };
        if c.is_empty() {
            notice(buf, area, "(no code)");
            return;
        }
        let h = area.height as usize;
        let d = digits(c.len().saturating_sub(1));
        let gutter = 2 + d + 1;
        let ann_w = c
            .annotations()
            .map(|(_, a)| str_width(a))
            .max()
            .map(|w| w.min(area.width as usize / 3))
            .filter(|&w| w > 0 && gutter + w + 2 < area.width as usize);
        let text_w = (area.width as usize).saturating_sub(gutter + ann_w.map_or(0, |w| w + 2));
        let max_text = c.lines().iter().map(|l| str_width(l)).max().unwrap_or(0);
        let max_y = c.len().saturating_sub(h);

        let following = ctx.auto_scroll.is_none_or(|a| a == ctx.scroll);
        clamp_scroll(ctx, max_text.saturating_sub(text_w), max_y);
        if following {
            if let Some(pc) = c.pc() {
                let y = follow_offset(pc, ctx.scroll.1 as usize, h).min(max_y);
                ctx.scroll.1 = y.min(u16::MAX as usize) as u16;
            }
            ctx.auto_scroll = Some(ctx.scroll);
        }
        let (sx, sy) = (ctx.scroll.0 as usize, ctx.scroll.1 as usize);

        let pc_style = Style::new().fg(style_color("current")).add_modifier(Modifier::BOLD);
        for (row, line) in c.lines().iter().enumerate().skip(sy).take(h) {
            let py = area.y + (row - sy) as u16;
            let hl = c.highlight_of(row);
            let base = hl.map_or(Style::new(), highlight_style);
            if hl.is_some() {
                fill_style(buf, area.x, py, area.width, base);
            }
            let is_pc = c.pc() == Some(row);
            let marker = if is_pc {
                Span::styled("▶ ", if hl.is_some() { base.add_modifier(Modifier::BOLD) } else { pc_style })
            } else {
                Span::raw("  ")
            };
            let num = Span::styled(format!("{row:>d$} "), if hl.is_some() { base } else { dim() });
            draw_spans(buf, area.x, py, gutter as u16, 0, &[marker, num]);
            let text_style = if is_pc { base.add_modifier(Modifier::BOLD) } else { base };
            if text_w > 0 {
                draw_spans(
                    buf,
                    area.x + gutter as u16,
                    py,
                    text_w as u16,
                    sx,
                    &[Span::styled(line.as_str(), text_style)],
                );
            }
            if let (Some(aw), Some(a)) = (ann_w, c.annotation(row)) {
                let ax = area.right() - aw as u16;
                let ann_style = if hl.is_some() { base } else { Style::new().fg(Color::Cyan) };
                draw_spans(
                    buf,
                    ax - 2,
                    py,
                    aw as u16 + 2,
                    0,
                    &[Span::styled("│ ", dim()), Span::styled(a, ann_style.add_modifier(Modifier::ITALIC))],
                );
            }
        }
    }
}
