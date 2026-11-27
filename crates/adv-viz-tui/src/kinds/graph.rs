use super::downcast;
use crate::util::{clamp_scroll, dim, draw_spans, notice, str_width};
use crate::{TuiCtx, TuiRenderer, highlight_style, style_color};
use adv_protocol::views::kinds;
use adv_viz::ViewState;
use adv_viz::primitives::GraphState;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};
use ratatui::symbols::Marker;
use ratatui::text::{Line, Span};
use ratatui::widgets::Widget;
use ratatui::widgets::canvas::{Canvas, Line as CLine};

/// `graph`: an adjacency list, one node per line: `a → b, c` for directed graphs, `a — b, c`
/// for undirected ones (using `successors`/`neighbors`). A highlighted node gets the style's
/// background on its id. A highlighted edge colors the neighbor's name in the style's color.
///
/// When at least one node has both `x` and `y` and the area is at least 40 columns wide, the
/// right 60% shows a braille [`Canvas`] plot. Edges are lines, in their highlight color or
/// dark grey, and node labels are printed at their positions. Positions are treated as screen
/// coordinates, with y growing downward as in AoC grids. Unpositioned nodes are left off the
/// plot. `scroll` scrolls the list: `(columns, lines)`.
pub struct GraphRenderer;

impl GraphRenderer {
    fn list(g: &GraphState, area: Rect, buf: &mut Buffer, ctx: &mut TuiCtx) {
        let arrow = if g.is_directed() { " → " } else { " — " };
        let mut rows: Vec<Vec<Span<'_>>> = Vec::with_capacity(g.node_count());
        for n in g.nodes() {
            let mut spans = Vec::new();
            let id_style = g.node_highlight_of(&n.id).map_or(Style::new(), highlight_style);
            spans.push(Span::styled(n.id.as_str(), id_style));
            if let Some(l) = &n.label
                && *l != n.id
            {
                spans.push(Span::styled(format!(" ({l})"), dim()));
            }
            let adj: Vec<&str> = if g.is_directed() { g.successors(&n.id).collect() } else { g.neighbors(&n.id) };
            if !adj.is_empty() {
                spans.push(Span::styled(arrow, dim()));
                for (i, m) in adj.iter().enumerate() {
                    if i > 0 {
                        spans.push(Span::styled(", ", dim()));
                    }
                    let st = g.edge_highlight_of(&n.id, m).map_or(Style::new(), |h| Style::new().fg(style_color(h)));
                    spans.push(Span::styled(*m, st));
                }
            }
            rows.push(spans);
        }
        let max_w = rows.iter().map(|r| r.iter().map(|s| str_width(&s.content)).sum::<usize>()).max().unwrap_or(0);
        let (sx, sy) = clamp_scroll(
            ctx,
            max_w.saturating_sub(area.width as usize),
            rows.len().saturating_sub(area.height as usize),
        );
        for (row, spans) in rows.iter().skip(sy).take(area.height as usize).enumerate() {
            draw_spans(buf, area.x, area.y + row as u16, area.width, sx, spans);
        }
    }

    fn plot(g: &GraphState, area: Rect, buf: &mut Buffer) {
        let pos: Vec<(f64, f64)> = g.nodes().filter_map(|n| Some((n.x?, n.y?))).collect();
        let (mut x0, mut x1, mut y0, mut y1) = (f64::MAX, f64::MIN, f64::MAX, f64::MIN);
        for &(x, y) in &pos {
            x0 = x0.min(x);
            x1 = x1.max(x);
            y0 = y0.min(y);
            y1 = y1.max(y);
        }
        let px = ((x1 - x0) * 0.08).max(0.5);
        let py = ((y1 - y0) * 0.08).max(0.5);
        let canvas = Canvas::default()
            .marker(Marker::Braille)
            .x_bounds([x0 - px, x1 + px])
            .y_bounds([-(y1 + py), -(y0 - py)])
            .paint(|c| {
                for e in g.edges() {
                    let (Some(a), Some(b)) = (g.node(&e.from), g.node(&e.to)) else { continue };
                    let (Some(ax), Some(ay), Some(bx), Some(by)) = (a.x, a.y, b.x, b.y) else { continue };
                    let color = g.edge_highlight_of(&e.from, &e.to).map_or(Color::DarkGray, style_color);
                    c.draw(&CLine::new(ax, -ay, bx, -by, color));
                }
                c.layer();
                for n in g.nodes() {
                    let (Some(x), Some(y)) = (n.x, n.y) else { continue };
                    let st = g.node_highlight_of(&n.id).map_or(Style::new().fg(Color::White), highlight_style);
                    c.print(x, -y, Line::styled(n.display_label().to_string(), st));
                }
            });
        canvas.render(area, buf);
    }
}

impl TuiRenderer for GraphRenderer {
    fn kind(&self) -> &'static str {
        kinds::GRAPH
    }
    fn render(&self, state: &dyn ViewState, area: Rect, buf: &mut Buffer, ctx: &mut TuiCtx) {
        let area = area.intersection(buf.area);
        if area.is_empty() {
            return;
        }
        let Some(g) = downcast!(state, GraphState, area, buf) else { return };
        if g.node_count() == 0 {
            notice(buf, area, "(empty graph)");
            return;
        }
        let positioned = g.nodes().any(|n| n.x.is_some() && n.y.is_some());
        if positioned && area.width >= 40 {
            let lw = area.width * 2 / 5;
            let list = Rect { width: lw - 1, ..area };
            let plot = Rect { x: area.x + lw, width: area.width - lw, ..area };
            Self::list(g, list, buf, ctx);
            for y in area.top()..area.bottom() {
                if let Some(c) = buf.cell_mut((area.x + lw - 1, y)) {
                    c.set_char('│').set_style(dim());
                }
            }
            Self::plot(g, plot, buf);
        } else {
            Self::list(g, area, buf, ctx);
        }
    }
}
