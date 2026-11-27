use super::downcast;
use crate::util::{clamp_scroll, digits, dim, draw_str, notice, str_width};
use crate::{TuiCtx, TuiRenderer, highlight_style, style_color};
use adv_protocol::views::kinds;
use adv_viz::ViewState;
use adv_viz::primitives::{BLANK, FxHashMap, GridState};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};

/// `grid`.
///
/// **1:1 mode.** Each cell takes `cell_width` columns. Its text is right-aligned in that space
/// and truncated if too wide. The palette style becomes the foreground color. A highlight
/// becomes the background color, with a contrasting black or white foreground. A marker's
/// label replaces the cell text, drawn bold in the marker's style color if it has one.
///
/// **Compact mode.** Each terminal cell is a `▀` whose foreground is the upper grid row and
/// whose background is the lower one, so one column per cell and two rows per line. The
/// color precedence is highlight > marker (its style color, or white) > palette. A blank `" "`
/// cell with no palette entry is "no color", which shows the terminal background. Markers
/// show as colored cells, not labels.
///
/// **Choosing the mode.** `ctx.compact` overrides the choice. Otherwise compact mode is used
/// when the grid does not fit 1:1 and [`grid_is_colorable`] is true. When compact is forced
/// on a grid that isn't colorable, unmapped symbols get a hashed `style_color(symbol)`.
///
/// **Scrolling and rulers.** `ctx.scroll` is in grid cells `(x, y)` in both modes and is
/// clamped. When the grid doesn't fit, the bottom line becomes a dim position indicator:
/// `x 10-89/1000 · y 0-37/1000 [· ▀ compact]`. With `rulers`, the top line labels columns
/// (every 1/2/5/10/… columns, so that labels don't touch) and a left gutter labels every
/// line's grid row.
///
/// **Cost.** Only the visible window is visited: one palette lookup per distinct visible
/// symbol, which is cached, plus one highlight probe per style and one marker probe per
/// cell, and only when the grid has highlights or markers.
pub struct GridRenderer;

/// True when every symbol in the grid's symbol table has a palette entry, ignoring the blank
/// `" "`. This decides whether compact mode can be chosen automatically. The table may still
/// hold symbols that are no longer on the grid. The check is O(palette size): a table larger
/// than palette + 1 can't be fully mapped.
pub fn grid_is_colorable(g: &GridState) -> bool {
    let pal = &g.props().palette;
    let syms = g.symbols();
    if syms.len() > pal.len() + 1 {
        return false;
    }
    syms.iter().enumerate().all(|(i, s)| i == BLANK as usize || pal.contains_key(s))
}

struct ColorCache<'g> {
    g: &'g GridState,
    hash_unmapped: bool,
    map: FxHashMap<u32, Option<Color>>,
}

impl ColorCache<'_> {
    #[inline]
    fn get(&mut self, id: u32) -> Option<Color> {
        if let Some(c) = self.map.get(&id) {
            return *c;
        }
        let sym = self.g.symbol(id);
        let c = match self.g.palette_style(sym) {
            Some(st) => Some(style_color(st)),
            None if self.hash_unmapped && id != BLANK => Some(style_color(sym)),
            None => None,
        };
        self.map.insert(id, c);
        c
    }
}

/// Draw one cell's text into `cw` columns (right-aligned, truncated).
#[inline]
fn put_cell(buf: &mut Buffer, px: u16, py: u16, cw: usize, text: &str, style: Style) {
    if cw == 1 {
        let mut it = text.chars();
        if let (Some(ch), None) = (it.next(), it.next())
            && unicode_width::UnicodeWidthChar::width(ch) == Some(1)
        {
            if let Some(c) = buf.cell_mut((px, py)) {
                c.set_char(ch).set_style(style);
            }
            return;
        }
    }
    for i in 0..cw as u16 {
        if let Some(c) = buf.cell_mut((px + i, py)) {
            c.set_char(' ').set_style(style);
        }
    }
    let w = str_width(text);
    let off = cw.saturating_sub(w) as u16;
    draw_str(buf, px + off, py, cw as u16 - off, text, style);
}

impl TuiRenderer for GridRenderer {
    fn kind(&self) -> &'static str {
        kinds::GRID
    }
    fn render(&self, state: &dyn ViewState, area: Rect, buf: &mut Buffer, ctx: &mut TuiCtx) {
        let area = area.intersection(buf.area);
        if area.is_empty() {
            return;
        }
        let Some(g) = downcast!(state, GridState, area, buf) else { return };
        let (gw, gh) = (g.width(), g.height());
        if gw == 0 || gh == 0 {
            notice(buf, area, "(empty grid)");
            return;
        }
        let cw = g.cell_width() as usize;
        let rulers = g.props().rulers;
        let gutter = if rulers { digits(gh - 1) + 1 } else { 0 };
        let top = usize::from(rulers);
        let aw = (area.width as usize).saturating_sub(gutter);
        let ah = (area.height as usize).saturating_sub(top);
        let fits_1 = gw * cw <= aw && gh <= ah;
        let compact = ctx.compact.unwrap_or_else(|| !fits_1 && grid_is_colorable(g));
        let (cell_cols, rows_per_line) = if compact { (1, 2) } else { (cw, 1) };
        let fits = gw * cell_cols <= aw && gh.div_ceil(rows_per_line) <= ah;
        let ah = if fits { ah } else { ah.saturating_sub(1) };
        let vis_cols = (aw / cell_cols).min(gw);
        let vis_rows = (ah * rows_per_line).min(gh);
        let (sx, sy) = clamp_scroll(ctx, gw - vis_cols.min(gw), gh - vis_rows.min(gh));
        let x0 = area.x + gutter as u16;
        let y0 = area.y + top as u16;

        if !fits {
            let status = format!(
                " x {}-{}/{} · y {}-{}/{}{}",
                sx,
                (sx + vis_cols).saturating_sub(1),
                gw,
                sy,
                (sy + vis_rows).saturating_sub(1),
                gh,
                if compact { " · ▀ compact" } else { "" }
            );
            draw_str(buf, area.x, area.bottom() - 1, area.width, &status, dim());
        }
        if vis_cols == 0 || vis_rows == 0 {
            return;
        }

        if rulers {
            let last = sx + vis_cols - 1;
            let lw = digits(last) + 1;
            let mut step = 1usize;
            let mut k = 0;
            while step * cell_cols < lw {
                step = [2, 5, 10][k % 3] * 10usize.pow((k / 3) as u32);
                k += 1;
            }
            for c in 0..vis_cols {
                let x = sx + c;
                if x % step == 0 {
                    let px = x0 + (c * cell_cols) as u16;
                    draw_str(buf, px, area.y, area.right() - px, &x.to_string(), dim());
                }
            }
            let lines = vis_rows.div_ceil(rows_per_line);
            for l in 0..lines {
                let y = sy + l * rows_per_line;
                let s = format!("{:>w$}", y, w = gutter - 1);
                draw_str(buf, area.x, y0 + l as u16, gutter as u16 - 1, &s, dim());
            }
        }

        let mut colors = ColorCache { g, hash_unmapped: compact, map: FxHashMap::default() };
        let has_hl = !g.highlights().is_empty();
        let has_mk = g.markers().next().is_some();

        if !compact {
            for r in 0..vis_rows {
                let y = sy + r;
                let ids = &g.row_ids(y)[sx..sx + vis_cols];
                let py = y0 + r as u16;
                for (c, &id) in ids.iter().enumerate() {
                    let x = sx + c;
                    let mut style = Style::new();
                    if let Some(f) = colors.get(id) {
                        style = style.fg(f);
                    }
                    if has_hl && let Some(h) = g.highlight_of(x as i64, y as i64) {
                        style = highlight_style(h);
                    }
                    let px = x0 + (c * cw) as u16;
                    if has_mk && let Some(m) = g.marker_at(x as i64, y as i64) {
                        let mut ms = style.add_modifier(Modifier::BOLD);
                        if let Some(st) = &m.style {
                            ms = ms.fg(style_color(st));
                        }
                        put_cell(buf, px, py, cw, &m.label, ms);
                        continue;
                    }
                    put_cell(buf, px, py, cw, g.symbol(id), style);
                }
            }
        } else {
            let mut ccolor = |x: usize, y: usize, id: u32| -> Option<Color> {
                if has_hl && let Some(h) = g.highlight_of(x as i64, y as i64) {
                    return Some(style_color(h));
                }
                if has_mk && let Some(m) = g.marker_at(x as i64, y as i64) {
                    return Some(m.style.as_deref().map_or(Color::White, style_color));
                }
                colors.get(id)
            };
            let lines = vis_rows.div_ceil(2);
            for l in 0..lines {
                let yt = sy + 2 * l;
                let yb = yt + 1;
                let rt = g.row_ids(yt);
                let rb: &[u32] = if yb < sy + vis_rows { g.row_ids(yb) } else { &[] };
                let py = y0 + l as u16;
                for c in 0..vis_cols {
                    let x = sx + c;
                    let t = ccolor(x, yt, rt[x]);
                    let b = rb.get(x).and_then(|&id| ccolor(x, yb, id));
                    let (ch, fg, bg) = match (t, b) {
                        (Some(t), Some(b)) => ('▀', t, b),
                        (Some(t), None) => ('▀', t, Color::Reset),
                        (None, Some(b)) => ('▄', b, Color::Reset),
                        (None, None) => (' ', Color::Reset, Color::Reset),
                    };
                    if let Some(cell) = buf.cell_mut((x0 + c as u16, py)) {
                        cell.set_char(ch);
                        cell.fg = fg;
                        cell.bg = bg;
                        cell.modifier = Modifier::empty();
                    }
                }
            }
        }
    }
}
