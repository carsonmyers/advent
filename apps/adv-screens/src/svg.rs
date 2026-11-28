//! A ratatui `Buffer` as an SVG "terminal window": one background rect per run of cells with
//! the same background, one `<text>` per run with the same style, stretched to the cell grid
//! (`textLength`) so columns line up whatever monospace font the viewer has.

use ratatui::buffer::Buffer;
use ratatui::style::{Color, Modifier};
use std::fmt::Write;

const CELL_W: f32 = 8.4;
const CELL_H: f32 = 18.0;
const FONT: f32 = 14.0;
const PAD: f32 = 14.0;
const BAR: f32 = 30.0;
const BG: &str = "#0f1419";
const FG: &str = "#d8dee9";

/// A dark terminal palette for the 16 named colors.
fn named(c: Color) -> Option<&'static str> {
    Some(match c {
        Color::Black => "#1c2128",
        Color::Red => "#e5534b",
        Color::Green => "#6bc46d",
        Color::Yellow => "#e0b04a",
        Color::Blue => "#539bf5",
        Color::Magenta => "#c678dd",
        Color::Cyan => "#56b6c2",
        Color::Gray => "#adbac7",
        Color::DarkGray => "#636e7b",
        Color::LightRed => "#ff7b72",
        Color::LightGreen => "#8ddb8c",
        Color::LightYellow => "#f2cc60",
        Color::LightBlue => "#79c0ff",
        Color::LightMagenta => "#d2a8ff",
        Color::LightCyan => "#76e3ea",
        Color::White => "#f0f6fc",
        _ => return None,
    })
}

/// xterm's 256-color table.
fn indexed(i: u8) -> String {
    const BASE: [&str; 16] = [
        "#000000", "#cd0000", "#00cd00", "#cdcd00", "#0000ee", "#cd00cd", "#00cdcd", "#e5e5e5", "#7f7f7f", "#ff0000",
        "#00ff00", "#ffff00", "#5c5cff", "#ff00ff", "#00ffff", "#ffffff",
    ];
    match i {
        0..=15 => BASE[i as usize].into(),
        16..=231 => {
            let i = i - 16;
            let v = |n: u8| if n == 0 { 0 } else { 55 + n * 40 };
            format!("#{:02x}{:02x}{:02x}", v(i / 36), v((i / 6) % 6), v(i % 6))
        }
        _ => {
            let g = 8 + (i - 232) * 10;
            format!("#{g:02x}{g:02x}{g:02x}")
        }
    }
}

fn color(c: Color, default: &str) -> String {
    match c {
        Color::Reset => default.into(),
        Color::Rgb(r, g, b) => format!("#{r:02x}{g:02x}{b:02x}"),
        Color::Indexed(i) => indexed(i),
        other => named(other).unwrap_or(default).into(),
    }
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// Text every monospace font has: ASCII, Latin, box drawing and block elements.
fn plain(s: &str) -> bool {
    s.chars().all(|c| c.is_ascii() || ('\u{a0}'..='\u{24f}').contains(&c) || ('\u{2500}'..='\u{259f}').contains(&c))
}

#[derive(PartialEq, Clone)]
struct Style {
    fg: String,
    bold: bool,
    italic: bool,
    underline: bool,
    dim: bool,
}

/// Render `buf` as a standalone SVG with a window frame titled `title`.
pub fn render(buf: &Buffer, title: &str) -> String {
    let (cols, rows) = (buf.area.width as usize, buf.area.height as usize);
    let width = cols as f32 * CELL_W + 2.0 * PAD;
    let height = rows as f32 * CELL_H + 2.0 * PAD + BAR;
    let mut out = String::new();
    let _ = write!(
        out,
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{width:.0}" height="{height:.0}" viewBox="0 0 {width:.0} {height:.0}">"#
    );
    let _ = write!(out, r#"<rect width="100%" height="100%" rx="10" fill="{BG}"/>"#);
    let _ = write!(
        out,
        r##"<rect width="100%" height="{BAR}" rx="10" fill="#1c2128"/><rect y="{}" width="100%" height="10" fill="#1c2128"/>"##,
        BAR - 10.0
    );
    for (i, c) in ["#ff5f57", "#febc2e", "#28c840"].iter().enumerate() {
        let _ = write!(out, r#"<circle cx="{}" cy="{}" r="6" fill="{c}"/>"#, 20.0 + i as f32 * 20.0, BAR / 2.0);
    }
    let _ = write!(
        out,
        r##"<text x="{}" y="{}" fill="#8b949e" font-family="Segoe UI, Helvetica, Arial, sans-serif" font-size="13" text-anchor="middle">{}</text>"##,
        width / 2.0,
        BAR / 2.0 + 4.5,
        escape(title)
    );
    let _ = write!(
        out,
        r#"<g font-family="Cascadia Mono, Consolas, Menlo, 'DejaVu Sans Mono', monospace" font-size="{FONT}">"#
    );
    let ox = PAD;
    let oy = PAD + BAR;
    for y in 0..rows {
        // Backgrounds.
        let mut x = 0;
        while x < cols {
            let cell = &buf[(x as u16, y as u16)];
            let rev = cell.modifier.contains(Modifier::REVERSED);
            let bg = if rev { color(cell.fg, FG) } else { color(cell.bg, BG) };
            let start = x;
            while x < cols {
                let c = &buf[(x as u16, y as u16)];
                let r = c.modifier.contains(Modifier::REVERSED);
                let b = if r { color(c.fg, FG) } else { color(c.bg, BG) };
                if b != bg {
                    break;
                }
                x += 1;
            }
            if bg != BG {
                let _ = write!(
                    out,
                    r#"<rect x="{:.1}" y="{:.1}" width="{:.1}" height="{CELL_H}" fill="{bg}"/>"#,
                    ox + start as f32 * CELL_W,
                    oy + y as f32 * CELL_H,
                    (x - start) as f32 * CELL_W
                );
            }
        }
        // Text runs.
        let mut x = 0;
        while x < cols {
            let style_of = |x: usize| {
                let c = &buf[(x as u16, y as u16)];
                let rev = c.modifier.contains(Modifier::REVERSED);
                Style {
                    fg: if rev { color(c.bg, BG) } else { color(c.fg, FG) },
                    bold: c.modifier.contains(Modifier::BOLD),
                    italic: c.modifier.contains(Modifier::ITALIC),
                    underline: c.modifier.contains(Modifier::UNDERLINED),
                    dim: c.modifier.contains(Modifier::DIM),
                }
            };
            let st = style_of(x);
            let start = x;
            let mut text = String::new();
            // A symbol (★ ✓ ⟳ …) gets its own element: a viewer may otherwise draw the whole
            // run in the fallback font that has the symbol, which is rarely monospace.
            let sym = !plain(buf[(x as u16, y as u16)].symbol());
            while x < cols && style_of(x) == st && (x == start || (!sym && plain(buf[(x as u16, y as u16)].symbol()))) {
                text.push_str(buf[(x as u16, y as u16)].symbol());
                x += 1;
                if sym {
                    break;
                }
            }
            if text.trim().is_empty() {
                continue;
            }
            let mut attrs = format!(r#" fill="{}""#, st.fg);
            if st.bold {
                attrs.push_str(r#" font-weight="bold""#);
            }
            if st.italic {
                attrs.push_str(r#" font-style="italic""#);
            }
            if st.underline {
                attrs.push_str(r#" text-decoration="underline""#);
            }
            if st.dim {
                attrs.push_str(r#" opacity="0.6""#);
            }
            let _ = write!(
                out,
                r#"<text x="{:.1}" y="{:.1}" textLength="{:.1}" lengthAdjust="spacingAndGlyphs" xml:space="preserve"{attrs}>{}</text>"#,
                ox + start as f32 * CELL_W,
                oy + y as f32 * CELL_H + FONT,
                (x - start) as f32 * CELL_W,
                escape(&text)
            );
        }
    }
    out.push_str("</g></svg>\n");
    out
}
