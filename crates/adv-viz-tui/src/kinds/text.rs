use super::downcast;
use crate::util::{clamp_scroll, draw_str, wrap};
use crate::{TuiCtx, TuiRenderer};
use adv_protocol::views::kinds;
use adv_viz::ViewState;
use adv_viz::primitives::TextState;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Style;

/// `text`: the text word-wrapped to the area width; `scroll.1` scrolls lines (`scroll.0` is
/// unused because lines are wrapped).
pub struct TextRenderer;

impl TuiRenderer for TextRenderer {
    fn kind(&self) -> &'static str {
        kinds::TEXT
    }
    fn render(&self, state: &dyn ViewState, area: Rect, buf: &mut Buffer, ctx: &mut TuiCtx) {
        if area.is_empty() {
            return;
        }
        let Some(s) = downcast!(state, TextState, area, buf) else { return };
        let lines = wrap(s.text(), area.width as usize);
        let (_, sy) = clamp_scroll(ctx, 0, lines.len().saturating_sub(area.height as usize));
        for (row, line) in lines.iter().skip(sy).take(area.height as usize).enumerate() {
            draw_str(buf, area.x, area.y + row as u16, area.width, line, Style::new());
        }
    }
}
