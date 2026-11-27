//! Puzzle [`Doc`] → wrapped ratatui [`Line`]s (a port of the CLI's `render.rs`, with styles
//! instead of ANSI tones).

use adv_core::doc::{Block, Doc, Inline};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};

/// Minimum wrap width (very narrow panes still get readable output).
const MIN_WIDTH: usize = 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tone {
    Plain,
    Heading,
    Em,
    Code,
    CodeEm,
    Link,
    Dim,
}

fn style(t: Tone) -> Style {
    match t {
        Tone::Plain => Style::new(),
        Tone::Heading => Style::new().fg(Color::Green).add_modifier(Modifier::BOLD),
        Tone::Em => Style::new().fg(Color::White).add_modifier(Modifier::BOLD),
        Tone::Code => Style::new().fg(Color::Cyan),
        Tone::CodeEm => Style::new().fg(Color::Yellow).add_modifier(Modifier::BOLD),
        Tone::Link => Style::new().fg(Color::Blue).add_modifier(Modifier::UNDERLINED),
        Tone::Dim => Style::new().fg(Color::DarkGray),
    }
}

type Piece = (Tone, String);
type Group = Vec<Piece>;

fn width_of(s: &str) -> usize {
    s.chars().count()
}

/// Render a whole document wrapped at `width` columns. Blocks are separated by one blank line.
pub fn render_doc(doc: &Doc, width: usize) -> Vec<Line<'static>> {
    let width = width.max(MIN_WIDTH);
    let mut out: Vec<Vec<Piece>> = Vec::new();
    for (i, block) in doc.blocks.iter().enumerate() {
        if i > 0 {
            out.push(Vec::new());
        }
        render_block(block, width, &mut out);
    }
    out.into_iter().map(to_line).collect()
}

fn to_line(pieces: Vec<Piece>) -> Line<'static> {
    let mut merged: Vec<Piece> = Vec::with_capacity(pieces.len());
    for (t, s) in pieces {
        match merged.last_mut() {
            Some((lt, ls)) if *lt == t => ls.push_str(&s),
            _ => merged.push((t, s)),
        }
    }
    Line::from(merged.into_iter().map(|(t, s)| Span::styled(s, style(t))).collect::<Vec<_>>())
}

fn render_block(block: &Block, width: usize, out: &mut Vec<Vec<Piece>>) {
    match block {
        Block::Heading { inlines, .. } => out.extend(wrap(&word_groups(inlines, Some(Tone::Heading)), width, &[], &[])),
        Block::Para { inlines } => out.extend(wrap(&word_groups(inlines, None), width, &[], &[])),
        Block::Code { text } => {
            for line in text.trim_end_matches('\n').split('\n') {
                let line = line.strip_suffix('\r').unwrap_or(line);
                out.push(vec![(Tone::Dim, "  │ ".into()), (Tone::Code, line.into())]);
            }
        }
        Block::List { ordered, items } => {
            for (n, item) in items.iter().enumerate() {
                let bullet = if *ordered { format!("  {}. ", n + 1) } else { "  • ".to_string() };
                let cont = " ".repeat(width_of(&bullet));
                let first = [(Tone::Plain, bullet)];
                let rest = [(Tone::Plain, cont)];
                let lines = wrap(&word_groups(item, None), width, &first, &rest);
                if lines.is_empty() {
                    out.push(first.to_vec());
                }
                out.extend(lines);
            }
        }
        Block::Rule => out.push(vec![(Tone::Dim, "─".repeat(width.min(40)))]),
    }
}

/// Whitespace-separated word groups keeping per-span tones; a link's URL becomes a dim group.
fn word_groups(inlines: &[Inline], force: Option<Tone>) -> Vec<Group> {
    let mut groups: Vec<Group> = Vec::new();
    let mut cur: Group = Vec::new();
    for inline in inlines {
        let (tone, text, url) = match inline {
            Inline::Text { text } => (Tone::Plain, text, None),
            Inline::Em { text } => (Tone::Em, text, None),
            Inline::Code { text } => (Tone::Code, text, None),
            Inline::CodeEm { text } => (Tone::CodeEm, text, None),
            Inline::Link { text, url } => (Tone::Link, text, Some(url)),
        };
        let tone = force.unwrap_or(tone);
        for c in text.chars() {
            if c.is_whitespace() {
                if !cur.is_empty() {
                    groups.push(std::mem::take(&mut cur));
                }
            } else {
                match cur.last_mut() {
                    Some((t, s)) if *t == tone => s.push(c),
                    _ => cur.push((tone, c.to_string())),
                }
            }
        }
        if let Some(url) = url
            && url != text
            && !url.is_empty()
        {
            if !cur.is_empty() {
                groups.push(std::mem::take(&mut cur));
            }
            groups.push(vec![(force.unwrap_or(Tone::Dim), format!("({url})"))]);
        }
    }
    if !cur.is_empty() {
        groups.push(cur);
    }
    groups
}

/// Greedy word wrap; a group wider than the line is placed on its own line (not split).
fn wrap(groups: &[Group], width: usize, first: &[Piece], rest: &[Piece]) -> Vec<Vec<Piece>> {
    let prefix_w = |p: &[Piece]| p.iter().map(|s| width_of(&s.1)).sum::<usize>();
    let mut lines = Vec::new();
    let mut line: Vec<Piece> = first.to_vec();
    let mut used = prefix_w(first);
    let mut empty = true;
    for g in groups {
        let gw: usize = g.iter().map(|s| width_of(&s.1)).sum();
        if !empty && used + 1 + gw > width {
            lines.push(std::mem::take(&mut line));
            line = rest.to_vec();
            used = prefix_w(rest);
            empty = true;
        }
        if !empty {
            line.push((Tone::Plain, " ".into()));
            used += 1;
        }
        line.extend(g.iter().cloned());
        used += gw;
        empty = false;
    }
    if !empty {
        lines.push(line);
    }
    lines
}

/// Plain text of a line (tests, hit-testing).
pub fn line_text(line: &Line<'_>) -> String {
    line.spans.iter().map(|s| s.content.as_ref()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(s: &str) -> Inline {
        Inline::Text { text: s.into() }
    }

    #[test]
    fn wraps_and_styles() {
        let doc = Doc {
            blocks: vec![
                Block::Heading { level: 2, inlines: vec![t("--- Day 1: Test ---")] },
                Block::Para {
                    inlines: vec![
                        t("the quick brown fox jumps over the lazy dog, answer "),
                        Inline::CodeEm { text: "42".into() },
                        t("."),
                    ],
                },
                Block::Code { text: "1 2\n3 4\n".into() },
                Block::List { ordered: true, items: vec![vec![t("a")], vec![t("b")]] },
                Block::Rule,
            ],
        };
        let lines = render_doc(&doc, 24);
        let text: Vec<String> = lines.iter().map(line_text).collect();
        assert_eq!(text[0], "--- Day 1: Test ---");
        assert!(text.iter().all(|l| width_of(l) <= 24), "{text:?}");
        assert!(text.iter().any(|l| l.contains("42.")), "glued punctuation: {text:?}");
        assert!(text.contains(&"  │ 1 2".to_string()));
        assert!(text.contains(&"  1. a".to_string()));
        assert!(text.last().unwrap().starts_with('─'));
        let answer = lines.iter().flat_map(|l| l.spans.iter()).find(|s| s.content.contains("42")).unwrap();
        assert_eq!(answer.style.fg, Some(Color::Yellow));
    }
}
