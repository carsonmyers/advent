use crate::util::{dim, draw_str};
use crate::{TuiCtx, TuiRegistry};
use adv_protocol::{LayoutNode, SplitDir};
use adv_viz::Scene;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::widgets::{Block, Widget};
use std::collections::BTreeMap;

/// Layout nesting deeper than this renders a placeholder (guards against hostile layouts).
const MAX_DEPTH: usize = 32;

/// Split `area` into `n` parts along `dir`, sizes proportional to `weights`.
///
/// * The weights are ratios, so `[2, 1]` and `[0.66, 0.33]` give the same split.
/// * Missing weights, and non-finite or negative ones, count as the mean of the valid ones,
///   or 1 if there are none. No weights at all means equal parts.
/// * If every weight is zero, the parts are equal.
/// * Cells are shared out by largest remainder, so the parts always tile `area` exactly.
///   Earlier children win ties.
pub fn split_area(area: Rect, dir: SplitDir, n: usize, weights: &[f32]) -> Vec<Rect> {
    if n == 0 {
        return vec![];
    }
    let valid: Vec<f64> = weights.iter().take(n).map(|&w| w as f64).filter(|w| w.is_finite() && *w >= 0.0).collect();
    let mean = if valid.is_empty() { 1.0 } else { valid.iter().sum::<f64>() / valid.len() as f64 };
    let mut w: Vec<f64> = (0..n)
        .map(|i| weights.get(i).map(|&x| x as f64).filter(|x| x.is_finite() && *x >= 0.0).unwrap_or(mean))
        .collect();
    let mut total: f64 = w.iter().sum();
    if total <= 0.0 {
        w = vec![1.0; n];
        total = n as f64;
    }
    let len = match dir {
        SplitDir::Horizontal => area.width,
        SplitDir::Vertical => area.height,
    } as usize;
    let exact: Vec<f64> = w.iter().map(|x| x / total * len as f64).collect();
    let mut sizes: Vec<usize> = exact.iter().map(|x| x.floor() as usize).collect();
    let mut rest = len - sizes.iter().sum::<usize>().min(len);
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|&a, &b| {
        let fa = exact[a] - exact[a].floor();
        let fb = exact[b] - exact[b].floor();
        fb.partial_cmp(&fa).unwrap_or(std::cmp::Ordering::Equal).then(a.cmp(&b))
    });
    for &i in order.iter().cycle().take(n * 2) {
        if rest == 0 {
            break;
        }
        if w[i] > 0.0 || total == 0.0 {
            sizes[i] += 1;
            rest -= 1;
        }
    }
    let mut pos = 0u16;
    sizes
        .into_iter()
        .map(|s| {
            let s = s as u16;
            let r = match dir {
                SplitDir::Horizontal => Rect { x: area.x + pos, width: s, ..area },
                SplitDir::Vertical => Rect { y: area.y + pos, height: s, ..area },
            };
            pos += s;
            r
        })
        .collect()
}

fn placeholder(area: Rect, buf: &mut Buffer, msg: &str) {
    let block = Block::bordered().border_style(Style::new().fg(Color::DarkGray));
    let inner = block.inner(area);
    block.render(area, buf);
    if !inner.is_empty() {
        draw_str(buf, inner.x, inner.y, inner.width, msg, dim().add_modifier(Modifier::ITALIC));
    }
}

pub(crate) fn render_node(
    reg: &TuiRegistry,
    scene: &Scene,
    node: &LayoutNode,
    area: Rect,
    buf: &mut Buffer,
    ctxs: &mut BTreeMap<String, TuiCtx>,
    depth: usize,
) {
    if area.is_empty() {
        return;
    }
    if depth > MAX_DEPTH {
        placeholder(area, buf, "(layout too deep)");
        return;
    }
    match node {
        LayoutNode::View { view } => match scene.view(view) {
            Some(v) => {
                let ctx = ctxs.entry(view.clone()).or_default();
                reg.render_view(v, area, buf, ctx);
            }
            None => placeholder(area, buf, &format!("unknown view {view:?}")),
        },
        LayoutNode::Split { split, children, weights } => {
            let rects = split_area(area, *split, children.len(), weights);
            for (child, r) in children.iter().zip(rects) {
                render_node(reg, scene, child, r, buf, ctxs, depth + 1);
            }
        }
    }
}
