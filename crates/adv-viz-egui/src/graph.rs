//! The `graph` renderer: nodes at given or auto-laid-out positions, zoom and pan.

use crate::nav::handle_zoom_pan;
use crate::style::{blend, contrast_text_color, style_color};
use crate::{EguiCtx, EguiRenderer, grid::canvas_size};
use adv_viz::ViewState;
use adv_viz::primitives::GraphState;
use egui::{Align2, FontId, Pos2, Rect, Sense, Stroke, Ui, Vec2, pos2, vec2};
use std::collections::VecDeque;

pub const GRAPH_MIN_ZOOM: f32 = 0.05;
pub const GRAPH_MAX_ZOOM: f32 = 50.0;

/// Deterministic node positions in the unit square, indexed like `g.nodes()`.
///
/// * If every node has `x`/`y`, they are used, normalized into `[0.05, 0.95]²` preserving the
///   aspect ratio (degenerate extents are centred).
/// * Otherwise unpositioned nodes are auto-laid-out — **directed:** layered BFS from the
///   nodes without predecessors (then from any unvisited node, in insertion order), layer → y,
///   order in layer → x; **undirected:** evenly on a circle in insertion order — while
///   positioned nodes keep their (normalized) coordinates.
pub fn graph_layout(g: &GraphState) -> Vec<Pos2> {
    let nodes: Vec<_> = g.nodes().collect();
    let n = nodes.len();
    let given: Vec<Option<Pos2>> = nodes
        .iter()
        .map(|nd| match (nd.x, nd.y) {
            (Some(x), Some(y)) if x.is_finite() && y.is_finite() => Some(pos2(x as f32, y as f32)),
            _ => None,
        })
        .collect();
    let given = normalize(&given);
    if given.iter().all(Option::is_some) {
        return given.into_iter().map(|p| p.unwrap_or(pos2(0.5, 0.5))).collect();
    }
    let auto = if g.is_directed() { layered(g) } else { circle(n) };
    given.into_iter().zip(auto).map(|(gv, a)| gv.unwrap_or(a)).collect()
}

fn normalize(pts: &[Option<Pos2>]) -> Vec<Option<Pos2>> {
    let mut min = pos2(f32::INFINITY, f32::INFINITY);
    let mut max = pos2(f32::NEG_INFINITY, f32::NEG_INFINITY);
    for p in pts.iter().flatten() {
        min = min.min(*p);
        max = max.max(*p);
    }
    if !min.x.is_finite() {
        return pts.to_vec();
    }
    let ext = (max - min).max_elem();
    pts.iter()
        .map(|p| {
            p.map(|p| {
                if ext <= 0.0 {
                    pos2(0.5, 0.5)
                } else {
                    let span = (max - min) / ext; // ≤ 1 per axis
                    let off = (Vec2::splat(1.0) - span) * 0.5;
                    let q = (p - min) / ext + off;
                    pos2(0.05 + 0.9 * q.x, 0.05 + 0.9 * q.y)
                }
            })
        })
        .collect()
}

/// Evenly spaced on a circle, first node at the top, clockwise.
pub fn circle(n: usize) -> Vec<Pos2> {
    if n == 1 {
        return vec![pos2(0.5, 0.5)];
    }
    (0..n)
        .map(|i| {
            let a = i as f32 / n as f32 * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
            pos2(0.5 + 0.45 * a.cos(), 0.5 + 0.45 * a.sin())
        })
        .collect()
}

fn layered(g: &GraphState) -> Vec<Pos2> {
    let nodes: Vec<_> = g.nodes().collect();
    let n = nodes.len();
    let mut layer = vec![usize::MAX; n];
    let mut order: Vec<usize> = Vec::with_capacity(n);
    let mut queue = VecDeque::new();
    let bfs = |start: usize, layer: &mut Vec<usize>, order: &mut Vec<usize>, queue: &mut VecDeque<usize>| {
        if layer[start] != usize::MAX {
            return;
        }
        layer[start] = 0;
        queue.push_back(start);
        while let Some(i) = queue.pop_front() {
            order.push(i);
            for s in g.successors(&nodes[i].id) {
                if let Some(j) = g.node_index(s)
                    && layer[j] == usize::MAX
                {
                    layer[j] = layer[i] + 1;
                    queue.push_back(j);
                }
            }
        }
    };
    for (i, nd) in nodes.iter().enumerate() {
        if g.predecessors(&nd.id).next().is_none() {
            bfs(i, &mut layer, &mut order, &mut queue);
        }
    }
    for i in 0..n {
        bfs(i, &mut layer, &mut order, &mut queue);
    }
    let layers = layer.iter().copied().filter(|&l| l != usize::MAX).max().map_or(1, |m| m + 1);
    let mut counts = vec![0usize; layers];
    for &l in &layer {
        counts[l] += 1;
    }
    let mut seen = vec![0usize; layers];
    let mut pos = vec![pos2(0.5, 0.5); n];
    for &i in &order {
        let l = layer[i];
        let k = seen[l];
        seen[l] += 1;
        pos[i] = pos2((k as f32 + 0.5) / counts[l] as f32, (l as f32 + 0.5) / layers as f32);
    }
    pos
}

/// Renderer for `graph` views.
#[derive(Default)]
pub struct GraphRenderer;

impl EguiRenderer for GraphRenderer {
    fn kind(&self) -> &'static str {
        adv_protocol::views::kinds::GRAPH
    }

    fn ui(&self, state: &dyn ViewState, ui: &mut Ui, ctx: &mut EguiCtx) {
        let Some(g) = state.as_any().downcast_ref::<GraphState>() else {
            ui.weak("graph: unexpected state type");
            return;
        };
        let size = canvas_size(ui, 360.0);
        let (resp, painter) = ui.allocate_painter(size, Sense::click_and_drag());
        let rect = resp.rect;
        if resp.double_clicked() {
            ctx.zoom = 1.0;
            ctx.pan = Vec2::ZERO;
        }
        handle_zoom_pan(ui, &resp, ctx, rect.center(), GRAPH_MIN_ZOOM, GRAPH_MAX_ZOOM);
        let visuals = ui.visuals().clone();
        painter.rect_filled(rect, 0.0, visuals.extreme_bg_color);
        let n = g.node_count();
        if n == 0 {
            painter.text(
                rect.center(),
                Align2::CENTER_CENTER,
                "(empty graph)",
                FontId::proportional(12.0),
                visuals.weak_text_color(),
            );
            return;
        }

        let s = (rect.width().min(rect.height()) - 16.0).max(16.0);
        let to_screen = |p: Pos2| rect.center() + ctx.pan + (p - pos2(0.5, 0.5)) * s * ctx.zoom;
        let pts: Vec<Pos2> = graph_layout(g).into_iter().map(to_screen).collect();
        let r = ((s / ((n as f32).sqrt() * 3.0)).clamp(2.0, 14.0) * ctx.zoom.sqrt()).clamp(2.0, 40.0);
        let view = rect.expand(r * 2.0);

        // Edges.
        let base_edge = Stroke::new(1.0, visuals.weak_text_color());
        let show_edge_labels = g.edge_count() <= 400 && r >= 6.0;
        for e in g.edges() {
            let (Some(a), Some(b)) = (g.node_index(&e.from), g.node_index(&e.to)) else { continue };
            let (pa, pb) = (pts[a], pts[b]);
            if !view.intersects(Rect::from_two_pos(pa, pb)) {
                continue;
            }
            let hl = g.edge_highlight_of(&e.from, &e.to);
            let stroke = hl.map_or(base_edge, |st| Stroke::new(2.5, style_color(st)));
            if a == b {
                painter.circle_stroke(pa + vec2(r, -r), r * 0.8, stroke);
                continue;
            }
            let d = pb - pa;
            let len = d.length();
            if len <= 2.0 * r {
                continue;
            }
            let dir = d / len;
            let start = pa + dir * r;
            let tip = pb - dir * r;
            painter.line_segment([start, tip], stroke);
            if g.is_directed() {
                let head = (r * 0.9).clamp(5.0, 12.0);
                let normal = vec2(-dir.y, dir.x);
                let back = tip - dir * head;
                painter.line_segment([tip, back + normal * head * 0.5], stroke);
                painter.line_segment([tip, back - normal * head * 0.5], stroke);
            }
            if show_edge_labels && let Some(l) = &e.label {
                painter.text(
                    start + (tip - start) * 0.5,
                    Align2::CENTER_BOTTOM,
                    l,
                    FontId::proportional(10.0),
                    visuals.text_color(),
                );
            }
        }

        // Nodes.
        let show_labels = r >= 6.0 && n <= 2000;
        let node_fill = visuals.widgets.inactive.bg_fill;
        let mut hovered: Option<usize> = None;
        let hover = resp.hover_pos();
        for (i, nd) in g.nodes().enumerate() {
            let p = pts[i];
            if !view.contains(p) {
                continue;
            }
            if let Some(h) = hover
                && h.distance(p) <= r.max(4.0)
            {
                hovered = Some(i);
            }
            let hl = g.node_highlight_of(&nd.id);
            let fill = hl.map_or(node_fill, |st| blend(visuals.extreme_bg_color, style_color(st), 0.9));
            painter.circle_filled(p, r, fill);
            painter.circle_stroke(p, r, Stroke::new(1.0, visuals.text_color()));
            if show_labels {
                let label = nd.display_label();
                if label.chars().count() <= 3 {
                    painter.text(
                        p,
                        Align2::CENTER_CENTER,
                        label,
                        FontId::proportional((r * 0.9).min(14.0)),
                        contrast_text_color(fill),
                    );
                } else {
                    painter.text(
                        p + vec2(r + 2.0, 0.0),
                        Align2::LEFT_CENTER,
                        label,
                        FontId::proportional(11.0),
                        visuals.text_color(),
                    );
                }
            }
        }

        if let Some(i) = hovered
            && let Some(nd) = g.nodes().nth(i)
        {
            painter.circle_stroke(pts[i], r + 2.0, Stroke::new(2.0, visuals.strong_text_color()));
            let id = nd.id.clone();
            let label = nd.label.clone();
            let hl = g.node_highlight_of(&id).map(str::to_string);
            let (outs, ins) = (g.successors(&id).count(), g.predecessors(&id).count());
            let degree = g.neighbors(&id).len();
            let directed = g.is_directed();
            resp.on_hover_ui_at_pointer(|ui| {
                ui.monospace(format!("id: {id}"));
                if let Some(l) = label {
                    ui.monospace(format!("label: {l}"));
                }
                if directed {
                    ui.monospace(format!("out: {outs}  in: {ins}"));
                } else {
                    ui.monospace(format!("degree: {degree}"));
                }
                if let Some(st) = hl {
                    ui.horizontal(|ui| {
                        ui.label("highlight:");
                        ui.colored_label(style_color(&st), st);
                    });
                }
            });
        }
    }
}
