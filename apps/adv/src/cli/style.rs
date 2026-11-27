//! Terminal styling with a global on/off switch (`--no-color`, `NO_COLOR`, non-TTY stdout).
//!
//! Every styled string in the CLI goes through [`paint`], so turning color off yields plain text
//! with no escape codes. The pure renderers take an explicit `color: bool` instead of reading the
//! global, which keeps them testable.

use crossterm::style::{Attribute, Color, ContentStyle, StyledContent};
use std::io::IsTerminal;
use std::sync::atomic::{AtomicBool, Ordering};

static COLOR: AtomicBool = AtomicBool::new(false);

/// Decide whether to emit ANSI styling: off with `--no-color`, a non-empty `NO_COLOR`, or when
/// stdout is not a terminal.
pub fn init(no_color_flag: bool) {
    let env_off = std::env::var_os("NO_COLOR").is_some_and(|v| !v.is_empty());
    let on = !no_color_flag && !env_off && std::io::stdout().is_terminal();
    COLOR.store(on, Ordering::Relaxed);
    if on {
        // Make sure Windows consoles interpret ANSI sequences (no-op elsewhere / when unsupported).
        #[cfg(windows)]
        let _ = crossterm::ansi_support::supports_ansi();
    }
}

pub fn enabled() -> bool {
    COLOR.load(Ordering::Relaxed)
}

/// Named text styles used across the CLI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Plain,
    Bold,
    Dim,
    /// Description emphasis (`<em>`): bright + bold.
    Em,
    /// Inline code.
    Code,
    /// Emphasized code (AoC answers): highlighted.
    CodeEm,
    /// Link text: underlined.
    Link,
    Heading,
    Good,
    Bad,
    Warn,
    Info,
    Star,
}

pub fn content_style(tone: Tone) -> ContentStyle {
    let mut s = ContentStyle::new();
    match tone {
        Tone::Plain => {}
        Tone::Bold => s.attributes.set(Attribute::Bold),
        Tone::Dim => {
            s.foreground_color = Some(Color::DarkGrey);
        }
        Tone::Em => {
            s.foreground_color = Some(Color::White);
            s.attributes.set(Attribute::Bold);
        }
        Tone::Code => s.foreground_color = Some(Color::Cyan),
        Tone::CodeEm => {
            s.foreground_color = Some(Color::Black);
            s.background_color = Some(Color::Yellow);
            s.attributes.set(Attribute::Bold);
        }
        Tone::Link => {
            s.foreground_color = Some(Color::Blue);
            s.attributes.set(Attribute::Underlined);
        }
        Tone::Heading => {
            s.foreground_color = Some(Color::Green);
            s.attributes.set(Attribute::Bold);
        }
        Tone::Good => {
            s.foreground_color = Some(Color::Green);
            s.attributes.set(Attribute::Bold);
        }
        Tone::Bad => {
            s.foreground_color = Some(Color::Red);
            s.attributes.set(Attribute::Bold);
        }
        Tone::Warn => s.foreground_color = Some(Color::Yellow),
        Tone::Info => s.foreground_color = Some(Color::Cyan),
        Tone::Star => {
            s.foreground_color = Some(Color::Yellow);
            s.attributes.set(Attribute::Bold);
        }
    }
    s
}

/// Style `text` when `color` is true; plain text otherwise.
pub fn paint_with(color: bool, tone: Tone, text: &str) -> String {
    if !color || tone == Tone::Plain || text.is_empty() {
        return text.to_string();
    }
    StyledContent::new(content_style(tone), text).to_string()
}

/// Style `text` according to the global color switch.
pub fn paint(tone: Tone, text: &str) -> String {
    paint_with(enabled(), tone, text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_when_disabled() {
        assert_eq!(paint_with(false, Tone::Bad, "x"), "x");
        assert_eq!(paint_with(true, Tone::Plain, "x"), "x");
        let s = paint_with(true, Tone::Bad, "x");
        assert!(s.contains('\u{1b}') && s.contains('x'));
    }
}
