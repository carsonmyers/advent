use super::downcast;
use crate::util::{clamp_scroll, digits, dim, draw_str, notice, str_width, truncate};
use crate::{TuiCtx, TuiRenderer, highlight_style, style_color};
use adv_protocol::views::kinds;
use adv_viz::ViewState;
use adv_viz::primitives::ArrayState;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use std::collections::BTreeMap;

/// `array`: a strip of boxed items, wrapped into bands that fit the width.
///
/// ```text
/// ┌─┐┌──┐┌─┐
/// │3││10││7│     ← item (highlight = background, border tinted)
/// └─┘└──┘└─┘
///  0  1   2      ← index (dim)
///  ^lo    ^hi    ← pointers (up to 3 rows to avoid overlaps)
/// ```
/// Several pointers on one index share a label (`^lo,mid`). Pointers at `len` are drawn in
/// an empty slot after the last item, and pointers further out are drawn there too as
/// `^name@index`. `scroll.1` scrolls lines.
pub struct ArrayRenderer;

const MAX_PTR_ROWS: usize = 3;

struct Band {
    /// (index, x offset, box width)
    items: Vec<(usize, usize, usize)>,
    /// (row, x offset, label)
    labels: Vec<(usize, usize, String)>,
    ptr_rows: usize,
}

impl Band {
    fn height(&self) -> usize {
        4 + self.ptr_rows
    }
}

fn place(rows: &mut Vec<usize>, x: usize, w: usize) -> usize {
    let r = match rows.iter().position(|&free| free <= x) {
        Some(r) => r,
        None if rows.len() < MAX_PTR_ROWS => {
            rows.push(0);
            rows.len() - 1
        }
        None => rows.len() - 1,
    };
    rows[r] = x + w + 1;
    r
}

impl TuiRenderer for ArrayRenderer {
    fn kind(&self) -> &'static str {
        kinds::ARRAY
    }
    fn render(&self, state: &dyn ViewState, area: Rect, buf: &mut Buffer, ctx: &mut TuiCtx) {
        let area = area.intersection(buf.area);
        if area.is_empty() {
            return;
        }
        let Some(a) = downcast!(state, ArrayState, area, buf) else { return };
        let n = a.len();
        let mut ptrs: BTreeMap<usize, Vec<&str>> = BTreeMap::new();
        for (name, i) in a.pointers() {
            ptrs.entry(i).or_default().push(name);
        }
        if n == 0 && ptrs.is_empty() {
            notice(buf, area, "(empty array)");
            return;
        }
        let max_w = (area.width as usize).max(3);
        let texts: Vec<_> = (0..n).map(|i| a.item_text(i).unwrap_or_default()).collect();

        // Layout bands.
        let mut bands: Vec<Band> = Vec::new();
        let mut cur = Band { items: vec![], labels: vec![], ptr_rows: 0 };
        let mut x = 0usize;
        for (i, t) in texts.iter().enumerate() {
            let w = (str_width(t).max(digits(i)) + 2).min(max_w);
            if x + w > max_w && !cur.items.is_empty() {
                bands.push(std::mem::replace(&mut cur, Band { items: vec![], labels: vec![], ptr_rows: 0 }));
                x = 0;
            }
            cur.items.push((i, x, w));
            x += w;
        }
        if x + 2 > max_w && ptrs.range(n..).next().is_some() && !cur.items.is_empty() {
            bands.push(std::mem::replace(&mut cur, Band { items: vec![], labels: vec![], ptr_rows: 0 }));
            x = 0;
        }
        let end_x = x + 1;
        bands.push(cur);
        let last = bands.len() - 1;
        for (bi, band) in bands.iter_mut().enumerate() {
            let mut rows = Vec::new();
            let mut labels = Vec::new();
            for &(i, bx, w) in &band.items {
                if let Some(names) = ptrs.get(&i) {
                    let label = format!("^{}", names.join(","));
                    let px = bx + (w - 1) / 2;
                    let r = place(&mut rows, px, str_width(&label));
                    labels.push((r, px, label));
                }
            }
            if bi == last {
                for (&i, names) in ptrs.range(n..) {
                    let label =
                        if i == n { format!("^{}", names.join(",")) } else { format!("^{}@{i}", names.join(",")) };
                    let r = place(&mut rows, end_x, str_width(&label));
                    labels.push((r, end_x, label));
                }
            }
            band.ptr_rows = rows.len();
            band.labels = labels;
        }

        let total: usize = bands.iter().map(Band::height).sum::<usize>() + bands.len() - 1;
        let (_, sy) = clamp_scroll(ctx, 0, total.saturating_sub(area.height as usize));
        let ptr_style = Style::new().fg(style_color("current")).add_modifier(Modifier::BOLD);
        let mut vy = 0usize;
        for band in &bands {
            let h = band.height();
            if vy + h > sy && vy < sy + area.height as usize {
                let line = |buf: &mut Buffer, dy: usize, x: usize, s: &str, style: Style| {
                    let v = vy + dy;
                    if v >= sy && v < sy + area.height as usize && x < area.width as usize {
                        let px = area.x + x as u16;
                        draw_str(buf, px, area.y + (v - sy) as u16, area.right() - px, s, style);
                    }
                };
                for &(i, bx, w) in &band.items {
                    let inner = w - 2;
                    let hl = a.highlight_of(i);
                    let border = hl.map_or(Style::new(), |h| Style::new().fg(style_color(h)));
                    let content = hl.map_or(Style::new(), highlight_style);
                    let bar = "─".repeat(inner);
                    line(buf, 0, bx, &format!("┌{bar}┐"), border);
                    line(buf, 1, bx, "│", border);
                    let t = &texts[i];
                    let tw = str_width(t).min(inner);
                    let pad = inner - tw;
                    let cell = format!("{}{}", " ".repeat(pad), truncate(t, inner));
                    line(buf, 1, bx + 1, &" ".repeat(inner), content);
                    line(buf, 1, bx + 1, &cell, content);
                    line(buf, 1, bx + 1 + inner, "│", border);
                    line(buf, 2, bx, &format!("└{bar}┘"), border);
                    let idx = i.to_string();
                    line(buf, 3, bx + (w - idx.len()) / 2, &idx, dim());
                }
                for (r, px, label) in &band.labels {
                    line(buf, 4 + r, *px, label, ptr_style);
                }
            }
            vy += h + 1;
        }
    }
}
