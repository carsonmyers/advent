//! The shared style table (identical in `adv-viz-egui`).

use ratatui::style::{Color, Style};

/// Named styles (`adv_protocol::views::styles`) → `#rrggbb`. Shared with the egui renderers.
pub const NAMED_STYLES: &[(&str, &str)] = &[
    ("current", "#ffcc00"),
    ("frontier", "#4da6ff"),
    ("visited", "#3a5f7a"),
    ("path", "#33cc66"),
    ("good", "#2ecc71"),
    ("bad", "#e74c3c"),
    ("dim", "#666666"),
];

/// Colors for other style names, indexed by `fnv1a32(name) % 12`. Shared with the egui renderers.
pub const HASH_PALETTE: [&str; 12] = [
    "#e6194b", "#3cb44b", "#ffe119", "#4363d8", "#f58231", "#911eb4", "#46f0f0", "#f032e6", "#bcf60c", "#fabebe",
    "#008080", "#e6beff",
];

/// Border/title color of a focused view.
pub const FOCUS_COLOR: Color = Color::Rgb(0xff, 0xcc, 0x00);

/// FNV-1a, 32-bit.
pub fn fnv1a32(s: &str) -> u32 {
    let mut h: u32 = 0x811c_9dc5;
    for b in s.bytes() {
        h ^= b as u32;
        h = h.wrapping_mul(0x0100_0193);
    }
    h
}

fn parse_hex(s: &str) -> Option<Color> {
    let hex = s.strip_prefix('#')?;
    if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let v = u32::from_str_radix(hex, 16).ok()?;
    Some(Color::Rgb((v >> 16) as u8, (v >> 8) as u8, v as u8))
}

/// Resolve a style name / `#rrggbb` / palette value to a color (see
/// `adv_protocol::views::styles`; unknown names hash to a stable color). **WP 2c.**
///
/// Rules (the shared style table, also used by `adv-viz-egui`):
/// 1. a name in [`NAMED_STYLES`] → its color;
/// 2. `#rrggbb` (case-insensitive) → that color;
/// 3. anything else → `HASH_PALETTE[fnv1a32(name) % 12]`.
///
/// Always returns `Color::Rgb`.
pub fn style_color(style: &str) -> Color {
    if let Some((_, hex)) = NAMED_STYLES.iter().find(|(n, _)| *n == style) {
        return parse_hex(hex).expect("valid table");
    }
    if let Some(c) = parse_hex(style) {
        return c;
    }
    parse_hex(HASH_PALETTE[(fnv1a32(style) % 12) as usize]).expect("valid table")
}

/// Black or white, whichever reads better on `bg` (perceived luminance).
pub fn contrast_fg(bg: Color) -> Color {
    match bg {
        Color::Rgb(r, g, b) => {
            let lum = 299 * r as u32 + 587 * g as u32 + 114 * b as u32;
            if lum > 140_000 { Color::Black } else { Color::White }
        }
        _ => Color::White,
    }
}

/// Style for a highlighted item: background = the style's color, foreground = contrasting.
pub fn highlight_style(style: &str) -> Style {
    let bg = style_color(style);
    Style::new().bg(bg).fg(contrast_fg(bg))
}
