use super::downcast;
use crate::util::{clamp_scroll, dim, draw_spans, fill_style, notice, str_width, truncate};
use crate::{TuiCtx, TuiRenderer, highlight_style};
use adv_protocol::views::kinds;
use adv_viz::ViewState;
use adv_viz::primitives::{MapState, display_value};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::Span;

/// `map`: a two-column `key │ value` table in the state's order (insertion or sorted). The key
/// column is as wide as the longest key, capped at half the area. A highlighted row gets the
/// style's background across the full width. `scroll.1` scrolls rows, `scroll.0` scrolls the
/// value column.
pub struct MapRenderer;

impl TuiRenderer for MapRenderer {
    fn kind(&self) -> &'static str {
        kinds::MAP
    }
    fn render(&self, state: &dyn ViewState, area: Rect, buf: &mut Buffer, ctx: &mut TuiCtx) {
        let area = area.intersection(buf.area);
        if area.is_empty() {
            return;
        }
        let Some(m) = downcast!(state, MapState, area, buf) else { return };
        if m.is_empty() {
            notice(buf, area, "(empty map)");
            return;
        }
        let kw = m.entries().map(|(k, _)| str_width(k)).max().unwrap_or(0).min(area.width as usize / 2).max(1);
        let vx = kw + 3;
        let vw = (area.width as usize).saturating_sub(vx);
        let max_val = m.entries().map(|(_, v)| str_width(&display_value(v))).max().unwrap_or(0);
        let (sx, sy) = clamp_scroll(ctx, max_val.saturating_sub(vw), m.len().saturating_sub(area.height as usize));
        for (row, (k, v)) in m.entries().skip(sy).take(area.height as usize).enumerate() {
            let py = area.y + row as u16;
            let hl = m.highlight_of(k);
            let base = hl.map_or(Style::new(), highlight_style);
            if hl.is_some() {
                fill_style(buf, area.x, py, area.width, base);
            }
            let key = truncate(k, kw);
            let key_line = format!("{key:<kw$}");
            let sep_style = if hl.is_some() { base } else { dim() };
            draw_spans(
                buf,
                area.x,
                py,
                area.width,
                0,
                &[Span::styled(key_line, base.add_modifier(Modifier::BOLD)), Span::styled(" │ ", sep_style)],
            );
            if vw > 0 {
                let val = display_value(v);
                draw_spans(buf, area.x + vx as u16, py, vw as u16, sx, &[Span::styled(val, base)]);
            }
        }
    }
}
