//! Style name → color, shared semantics with the TUI renderer (`adv-viz-tui`).

use egui::Color32;

/// Fixed colors of the named styles in `adv_protocol::views::styles`. Chosen to be readable on
/// both the light and the dark egui theme. Identical to the TUI mapping.
pub const NAMED_STYLES: &[(&str, Color32)] = &[
    ("current", Color32::from_rgb(0xff, 0xcc, 0x00)),
    ("frontier", Color32::from_rgb(0x4d, 0xa6, 0xff)),
    ("visited", Color32::from_rgb(0x3a, 0x5f, 0x7a)),
    ("path", Color32::from_rgb(0x33, 0xcc, 0x66)),
    ("good", Color32::from_rgb(0x2e, 0xcc, 0x71)),
    ("bad", Color32::from_rgb(0xe7, 0x4c, 0x3c)),
    ("dim", Color32::from_rgb(0x66, 0x66, 0x66)),
];

/// Curated list used for style names that are neither named nor `#rrggbb`, indexed by
/// [`fnv1a32`] of the name modulo its length. Identical to the TUI list.
pub const HASH_PALETTE: [Color32; 12] = [
    Color32::from_rgb(0xe6, 0x19, 0x4b),
    Color32::from_rgb(0x3c, 0xb4, 0x4b),
    Color32::from_rgb(0xff, 0xe1, 0x19),
    Color32::from_rgb(0x43, 0x63, 0xd8),
    Color32::from_rgb(0xf5, 0x82, 0x31),
    Color32::from_rgb(0x91, 0x1e, 0xb4),
    Color32::from_rgb(0x46, 0xf0, 0xf0),
    Color32::from_rgb(0xf0, 0x32, 0xe6),
    Color32::from_rgb(0xbc, 0xf6, 0x0c),
    Color32::from_rgb(0xfa, 0xbe, 0xbe),
    Color32::from_rgb(0x00, 0x80, 0x80),
    Color32::from_rgb(0xe6, 0xbe, 0xff),
];

/// FNV-1a, 32 bit.
pub fn fnv1a32(bytes: &[u8]) -> u32 {
    let mut h: u32 = 0x811c_9dc5;
    for &b in bytes {
        h ^= b as u32;
        h = h.wrapping_mul(0x0100_0193);
    }
    h
}

/// Parse exactly `#rrggbb` (case-insensitive hex digits).
pub fn parse_hex_color(s: &str) -> Option<Color32> {
    let hex = s.strip_prefix('#')?;
    if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let v = u32::from_str_radix(hex, 16).ok()?;
    Some(Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8))
}

/// Style name / `#rrggbb` → color (same semantics as the TUI):
/// * a name from `adv_protocol::views::styles` → its entry in [`NAMED_STYLES`];
/// * `#rrggbb` → that color;
/// * anything else → `HASH_PALETTE[fnv1a32(name) % 12]` (stable across runs and platforms).
pub fn style_color(style: &str) -> Color32 {
    if let Some((_, c)) = NAMED_STYLES.iter().find(|(n, _)| *n == style) {
        return *c;
    }
    if let Some(c) = parse_hex_color(style) {
        return c;
    }
    HASH_PALETTE[(fnv1a32(style.as_bytes()) % HASH_PALETTE.len() as u32) as usize]
}

/// Black or white, whichever reads better on `bg`.
pub fn contrast_text_color(bg: Color32) -> Color32 {
    let l = 0.299 * bg.r() as f32 + 0.587 * bg.g() as f32 + 0.114 * bg.b() as f32;
    if l > 140.0 { Color32::BLACK } else { Color32::WHITE }
}

/// `fg` alpha-blended over opaque `bg` with opacity `t` (0..=1); result is opaque.
pub fn blend(bg: Color32, fg: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let m = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t).round() as u8;
    Color32::from_rgb(m(bg.r(), fg.r()), m(bg.g(), fg.g()), m(bg.b(), fg.b()))
}

/// Fill of a highlighted row/cell drawn under text: the style color, softened so text in the
/// theme's text color stays readable.
pub(crate) fn highlight_fill(ui: &egui::Ui, style: &str) -> Color32 {
    let bg = ui.visuals().extreme_bg_color;
    blend(bg, style_color(style), 0.55)
}
