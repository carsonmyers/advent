//! Small drawing helpers shared by the built-in renderers (public so custom renderers can use
//! them too). All of them clip to the given area/width and never panic on tiny areas.

use crate::TuiCtx;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::Span;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

/// Display width of a string in terminal columns.
pub fn str_width(s: &str) -> usize {
    UnicodeWidthStr::width(s)
}

/// Number of decimal digits of `n` (at least 1).
pub fn digits(n: usize) -> usize {
    let mut d = 1;
    let mut n = n / 10;
    while n > 0 {
        d += 1;
        n /= 10;
    }
    d
}

/// Clamp `ctx.scroll` to `0..=max` on each axis (writing the result back) and return it.
pub fn clamp_scroll(ctx: &mut TuiCtx, max_x: usize, max_y: usize) -> (usize, usize) {
    let mx = max_x.min(u16::MAX as usize) as u16;
    let my = max_y.min(u16::MAX as usize) as u16;
    ctx.scroll = (ctx.scroll.0.min(mx), ctx.scroll.1.min(my));
    (ctx.scroll.0 as usize, ctx.scroll.1 as usize)
}

/// Wrap `text` to `width` columns: lines are split on `\n`, then broken at the last space
/// that fits (or mid-word when a word is longer than the width). Empty lines are kept.
pub fn wrap(text: &str, width: usize) -> Vec<String> {
    let width = width.max(1);
    let mut out = Vec::new();
    for raw in text.split('\n') {
        let raw = raw.strip_suffix('\r').unwrap_or(raw);
        let mut line = String::new();
        let mut w = 0usize;
        let mut last_space: Option<(usize, usize)> = None; // (byte idx after space, width there)
        for ch in raw.chars() {
            let cw = UnicodeWidthChar::width(ch).unwrap_or(0);
            if w + cw > width && !line.is_empty() {
                if ch == ' ' {
                    // Break at this space and drop it.
                    out.push(std::mem::take(&mut line));
                    w = 0;
                    last_space = None;
                    continue;
                }
                match last_space {
                    Some((b, bw)) if b < line.len() => {
                        let rest = line.split_off(b);
                        out.push(std::mem::take(&mut line));
                        line = rest;
                        w -= bw;
                    }
                    _ => {
                        out.push(std::mem::take(&mut line));
                        w = 0;
                    }
                }
                last_space = None;
            }
            line.push(ch);
            w += cw;
            if ch == ' ' {
                last_space = Some((line.len(), w));
            }
        }
        out.push(line);
    }
    out
}

/// Draw `spans` on row `y` starting at column `x`, at most `width` columns, after skipping the
/// first `skip` columns of the content (horizontal scroll). Returns the columns drawn.
pub fn draw_spans(buf: &mut Buffer, x: u16, y: u16, width: u16, skip: usize, spans: &[Span<'_>]) -> u16 {
    if !buf.area.contains((x, y).into()) {
        return 0;
    }
    let width = width.min(buf.area.right() - x) as usize;
    let mut col = 0usize; // content column
    let mut drawn = 0usize;
    for span in spans {
        for ch in span.content.chars() {
            let cw = UnicodeWidthChar::width(ch).unwrap_or(0);
            if cw == 0 {
                continue;
            }
            if col < skip {
                col += cw;
                if col > skip {
                    // A wide char straddling the scroll edge: pad.
                    let pad = (col - skip).min(width - drawn);
                    for _ in 0..pad {
                        if let Some(c) = buf.cell_mut((x + drawn as u16, y)) {
                            c.set_char(' ').set_style(span.style);
                        }
                        drawn += 1;
                    }
                }
                continue;
            }
            if drawn + cw > width {
                return drawn as u16;
            }
            if let Some(c) = buf.cell_mut((x + drawn as u16, y)) {
                c.set_char(ch).set_style(span.style);
            }
            for i in 1..cw {
                if let Some(c) = buf.cell_mut((x + (drawn + i) as u16, y)) {
                    c.set_symbol("").set_style(span.style);
                }
            }
            drawn += cw;
            col += cw;
        }
    }
    drawn as u16
}

/// Draw a single string (see [`draw_spans`]).
pub fn draw_str(buf: &mut Buffer, x: u16, y: u16, width: u16, s: &str, style: Style) -> u16 {
    draw_spans(buf, x, y, width, 0, &[Span::styled(s, style)])
}

/// Fill `width` cells of row `y` from `x` with `style` (keeps symbols).
pub fn fill_style(buf: &mut Buffer, x: u16, y: u16, width: u16, style: Style) {
    buf.set_style(Rect::new(x, y, width, 1).intersection(buf.area), style);
}

/// Dim grey text style used for gutters, rulers and status lines.
pub fn dim() -> Style {
    Style::new().fg(Color::DarkGray)
}

/// A one-line notice (e.g. `(empty)`) at the top-left of `area`.
pub fn notice(buf: &mut Buffer, area: Rect, msg: &str) {
    if !area.is_empty() {
        draw_str(buf, area.x, area.y, area.width, msg, dim().add_modifier(Modifier::ITALIC));
    }
}

/// Draw any JSON value pretty-printed with x/y scrolling (used by the fallback renderer).
pub fn render_json(value: &serde_json::Value, area: Rect, buf: &mut Buffer, ctx: &mut TuiCtx) {
    if area.is_empty() {
        return;
    }
    if value.is_null() {
        notice(buf, area, "(no data)");
        return;
    }
    let text = serde_json::to_string_pretty(value).unwrap_or_default();
    let lines: Vec<&str> = text.lines().collect();
    let max_w = lines.iter().map(|l| str_width(l)).max().unwrap_or(0);
    let (sx, sy) =
        clamp_scroll(ctx, max_w.saturating_sub(area.width as usize), lines.len().saturating_sub(area.height as usize));
    for (row, line) in lines.iter().skip(sy).take(area.height as usize).enumerate() {
        draw_spans(buf, area.x, area.y + row as u16, area.width, sx, &[Span::raw(*line)]);
    }
}

/// The longest prefix of `s` that fits in `width` columns.
pub fn truncate(s: &str, width: usize) -> &str {
    let mut w = 0;
    for (i, ch) in s.char_indices() {
        w += UnicodeWidthChar::width(ch).unwrap_or(0);
        if w > width {
            return &s[..i];
        }
    }
    s
}
