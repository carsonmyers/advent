use super::downcast;
use crate::util::{clamp_scroll, dim, draw_spans, notice};
use crate::{TuiCtx, TuiRenderer, highlight_style, style_color};
use adv_protocol::views::kinds;
use adv_viz::ViewState;
use adv_viz::primitives::MemoryState;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::Span;
use std::collections::BTreeMap;

/// `memory`: a dump of `row_width` cells per row, `addr: v v v …  ◀ ip,sp`.
///
/// * Addresses and values use the view's radix. Values are right-aligned to the widest value
///   in the visible rows.
/// * A highlighted cell gets the style's background.
/// * A cell that a pointer targets is bold and underlined in the `current` color, and the
///   pointer names are listed at the end of the row.
/// * `scroll` is `(columns, rows)`.
pub struct MemoryRenderer;

impl TuiRenderer for MemoryRenderer {
    fn kind(&self) -> &'static str {
        kinds::MEMORY
    }
    fn render(&self, state: &dyn ViewState, area: Rect, buf: &mut Buffer, ctx: &mut TuiCtx) {
        let area = area.intersection(buf.area);
        if area.is_empty() {
            return;
        }
        let Some(m) = downcast!(state, MemoryState, area, buf) else { return };
        if m.is_empty() {
            notice(buf, area, "(empty memory)");
            return;
        }
        let rw = m.row_width().max(1);
        let rows = m.len().div_ceil(rw);
        let h = area.height as usize;
        let mut ptrs: BTreeMap<i64, Vec<&str>> = BTreeMap::new();
        for (n, a) in m.pointers() {
            ptrs.entry(a).or_default().push(n);
        }
        let aw = m.format_value(m.base()).len().max(m.format_value(m.end() - 1).len());
        // Value width over the rows that can be visible at the current scroll.
        let sy0 = (ctx.scroll.1 as usize).min(rows.saturating_sub(h));
        let vis = &m.cells()[sy0 * rw..((sy0 + h) * rw).min(m.len())];
        let vw = vis.iter().map(|&v| m.format_value(v).len()).max().unwrap_or(1);
        let line_w = aw + 1 + rw * (vw + 1) + 2 + ptrs.values().map(|v| v.join(",").len() + 2).max().unwrap_or(0);
        let (sx, sy) = clamp_scroll(ctx, line_w.saturating_sub(area.width as usize), rows.saturating_sub(h));

        let ptr_style = Style::new().fg(style_color("current")).add_modifier(Modifier::BOLD | Modifier::UNDERLINED);
        for r in sy..(sy + h).min(rows) {
            let row_addr = m.base() + (r * rw) as i64;
            let mut spans: Vec<Span<'_>> = vec![Span::styled(format!("{:>aw$}:", m.format_value(row_addr)), dim())];
            let mut names: Vec<&str> = Vec::new();
            for k in 0..rw {
                let addr = row_addr + k as i64;
                let Some(v) = m.get(addr) else { break };
                let mut st = m.highlight_of(addr).map_or(Style::new(), highlight_style);
                if let Some(ns) = ptrs.get(&addr) {
                    st = if m.highlight_of(addr).is_some() {
                        st.add_modifier(Modifier::BOLD | Modifier::UNDERLINED)
                    } else {
                        ptr_style
                    };
                    names.extend(ns.iter().copied());
                }
                spans.push(Span::raw(" "));
                spans.push(Span::styled(format!("{:>vw$}", m.format_value(v)), st));
            }
            if !names.is_empty() {
                spans.push(Span::styled(
                    format!("  ◀ {}", names.join(",")),
                    ptr_style.remove_modifier(Modifier::UNDERLINED),
                ));
            }
            draw_spans(buf, area.x, area.y + (r - sy) as u16, area.width, sx, &spans);
        }
    }
}
