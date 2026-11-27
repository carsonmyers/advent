use super::downcast;
use crate::util::{clamp_scroll, dim, draw_spans, notice, str_width};
use crate::{TuiCtx, TuiRenderer, highlight_style};
use adv_protocol::views::kinds;
use adv_viz::ViewState;
use adv_viz::primitives::TreeState;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::Span;

/// `tree`: an indented outline in DFS pre-order with `├─ `/`└─ ` connectors and `│  ` guides
/// for open ancestors. Roots have no connector. A highlighted node's label gets the style's
/// background. `scroll` is `(columns, lines)`.
pub struct TreeRenderer;

/// The outline as `(prefix, node id)` lines (exposed for tests and other front ends).
pub fn tree_lines(t: &TreeState) -> Vec<(String, &str)> {
    // Iterative DFS (deep trees must not overflow the stack): (id, guides of its children,
    // connector for itself).
    let mut out = Vec::with_capacity(t.len());
    let mut stack: Vec<(&str, String, &str)> =
        t.roots().iter().rev().map(|r| (r.as_str(), String::new(), "")).collect();
    while let Some((id, guides, conn)) = stack.pop() {
        let child_guides = if conn.is_empty() {
            String::new()
        } else {
            out.push((format!("{guides}{conn}"), id));
            format!("{guides}{}", if conn == "└─ " { "   " } else { "│  " })
        };
        if conn.is_empty() {
            out.push((String::new(), id));
        }
        let kids = t.children(id);
        for (i, k) in kids.iter().enumerate().rev() {
            let c = if i + 1 == kids.len() { "└─ " } else { "├─ " };
            stack.push((k.as_str(), child_guides.clone(), c));
        }
    }
    out
}

impl TuiRenderer for TreeRenderer {
    fn kind(&self) -> &'static str {
        kinds::TREE
    }
    fn render(&self, state: &dyn ViewState, area: Rect, buf: &mut Buffer, ctx: &mut TuiCtx) {
        let area = area.intersection(buf.area);
        if area.is_empty() {
            return;
        }
        let Some(t) = downcast!(state, TreeState, area, buf) else { return };
        if t.is_empty() {
            notice(buf, area, "(empty tree)");
            return;
        }
        let lines = tree_lines(t);
        let max_w = lines.iter().map(|(p, id)| str_width(p) + str_width(t.label(id).unwrap_or(id))).max().unwrap_or(0);
        let (sx, sy) = clamp_scroll(
            ctx,
            max_w.saturating_sub(area.width as usize),
            lines.len().saturating_sub(area.height as usize),
        );
        for (row, (prefix, id)) in lines.iter().skip(sy).take(area.height as usize).enumerate() {
            let label = t.label(id).unwrap_or(id);
            let style = t.highlight_of(id).map_or(Style::new(), highlight_style);
            draw_spans(
                buf,
                area.x,
                area.y + row as u16,
                area.width,
                sx,
                &[Span::styled(prefix.as_str(), dim()), Span::styled(label, style)],
            );
        }
    }
}
