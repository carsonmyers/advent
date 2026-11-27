//! Pure rendering of a puzzle [`Doc`] to styled, wrapped terminal lines.
//!
//! [`render_doc`] produces [`StyledLine`]s (lists of [`Span`]s with a [`Tone`]); [`line_to_string`]
//! turns one into text, with or without ANSI styling. Nothing here touches the terminal.

use super::style::{Tone, paint_with};
use adv_core::doc::{Block, Doc, Inline};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Span {
    pub tone: Tone,
    pub text: String,
}

impl Span {
    pub fn new(tone: Tone, text: impl Into<String>) -> Self {
        Self { tone, text: text.into() }
    }
}

pub type StyledLine = Vec<Span>;

/// Minimum wrap width (very narrow terminals still get readable output).
const MIN_WIDTH: usize = 20;

/// Display width of a string (char count; good enough for AoC's mostly-ASCII text).
pub fn width_of(s: &str) -> usize {
    s.chars().count()
}

/// Render a whole document wrapped at `width` columns. Blocks are separated by one blank line.
pub fn render_doc(doc: &Doc, width: usize) -> Vec<StyledLine> {
    let width = width.max(MIN_WIDTH);
    let mut out: Vec<StyledLine> = Vec::new();
    for (i, block) in doc.blocks.iter().enumerate() {
        if i > 0 {
            out.push(Vec::new());
        }
        render_block(block, width, &mut out);
    }
    out
}

fn render_block(block: &Block, width: usize, out: &mut Vec<StyledLine>) {
    match block {
        Block::Heading { inlines, .. } => {
            let groups = word_groups(inlines, Some(Tone::Heading));
            out.extend(wrap(&groups, width, &[], &[]));
        }
        Block::Para { inlines } => {
            let groups = word_groups(inlines, None);
            out.extend(wrap(&groups, width, &[], &[]));
        }
        Block::Code { text } => {
            for line in text.trim_end_matches('\n').split('\n') {
                let line = line.strip_suffix('\r').unwrap_or(line);
                out.push(vec![Span::new(Tone::Dim, "  │ "), Span::new(Tone::Code, line)]);
            }
        }
        Block::List { ordered, items } => {
            for (n, item) in items.iter().enumerate() {
                let bullet = if *ordered { format!("  {}. ", n + 1) } else { "  • ".to_string() };
                let cont = " ".repeat(width_of(&bullet));
                let groups = word_groups(item, None);
                let first = [Span::new(Tone::Plain, bullet)];
                let rest = [Span::new(Tone::Plain, cont)];
                let lines = wrap(&groups, width, &first, &rest);
                if lines.is_empty() {
                    out.push(first.to_vec());
                }
                out.extend(lines);
            }
        }
        Block::Rule => out.push(vec![Span::new(Tone::Dim, "─".repeat(width.min(40)))]),
    }
}

/// A run of spans with no whitespace between them (wrapped as a unit).
type Group = Vec<Span>;

/// Split inlines into whitespace-separated word groups, keeping per-span tones. Text glued to a
/// styled run (e.g. `` `x`, `` with the comma outside the code) stays in one group. A link's URL is
/// appended as a dim `(url)` group. `force` overrides every tone (headings).
fn word_groups(inlines: &[Inline], force: Option<Tone>) -> Vec<Group> {
    let mut groups: Vec<Group> = Vec::new();
    let mut cur: Group = Vec::new();
    let push_char = |cur: &mut Group, tone: Tone, c: char| match cur.last_mut() {
        Some(last) if last.tone == tone => last.text.push(c),
        _ => cur.push(Span::new(tone, c.to_string())),
    };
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
                push_char(&mut cur, tone, c);
            }
        }
        if let Some(url) = url
            && url != text
            && !url.is_empty()
        {
            if !cur.is_empty() {
                groups.push(std::mem::take(&mut cur));
            }
            groups.push(vec![Span::new(force.unwrap_or(Tone::Dim), format!("({url})"))]);
        }
    }
    if !cur.is_empty() {
        groups.push(cur);
    }
    groups
}

/// Greedy word wrap. `first` prefixes the first line, `rest` the following ones. A group wider
/// than the line is placed on its own line (not split).
fn wrap(groups: &[Group], width: usize, first: &[Span], rest: &[Span]) -> Vec<StyledLine> {
    let prefix_w = |p: &[Span]| p.iter().map(|s| width_of(&s.text)).sum::<usize>();
    let mut lines = Vec::new();
    let mut line: StyledLine = first.to_vec();
    let mut used = prefix_w(first);
    let mut empty = true;
    for g in groups {
        let gw: usize = g.iter().map(|s| width_of(&s.text)).sum();
        if !empty && used + 1 + gw > width {
            lines.push(merge(std::mem::take(&mut line)));
            line = rest.to_vec();
            used = prefix_w(rest);
            empty = true;
        }
        if !empty {
            line.push(Span::new(Tone::Plain, " "));
            used += 1;
        }
        line.extend(g.iter().cloned());
        used += gw;
        empty = false;
    }
    if !empty {
        lines.push(merge(line));
    }
    lines
}

/// Merge adjacent spans of the same tone (fewer escape sequences, simpler tests).
fn merge(line: StyledLine) -> StyledLine {
    let mut out: StyledLine = Vec::with_capacity(line.len());
    for s in line {
        match out.last_mut() {
            Some(last) if last.tone == s.tone => last.text.push_str(&s.text),
            _ => out.push(s),
        }
    }
    out
}

/// One styled line as a string (ANSI-styled when `color`).
pub fn line_to_string(line: &StyledLine, color: bool) -> String {
    line.iter().map(|s| paint_with(color, s.tone, &s.text)).collect()
}

/// The whole rendered doc as text, one `\n`-terminated line per styled line.
pub fn doc_to_string(doc: &Doc, width: usize, color: bool) -> String {
    let mut s = String::new();
    for l in render_doc(doc, width) {
        s.push_str(line_to_string(&l, color).trim_end());
        s.push('\n');
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(s: &str) -> Inline {
        Inline::Text { text: s.into() }
    }

    fn plain(lines: &[StyledLine]) -> Vec<String> {
        lines.iter().map(|l| line_to_string(l, false)).collect()
    }

    #[test]
    fn wraps_paragraphs_at_width() {
        let doc = Doc {
            blocks: vec![Block::Para {
                inlines: vec![t("the quick brown fox jumps over the lazy dog and keeps on running")],
            }],
        };
        let lines = plain(&render_doc(&doc, 20));
        assert!(lines.iter().all(|l| width_of(l) <= 20), "{lines:?}");
        assert_eq!(lines.join(" "), "the quick brown fox jumps over the lazy dog and keeps on running");
    }

    #[test]
    fn tones_and_glued_punctuation() {
        let doc = Doc {
            blocks: vec![Block::Para {
                inlines: vec![
                    t("Answer is "),
                    Inline::CodeEm { text: "42".into() },
                    t(", see "),
                    Inline::Code { text: "x+y".into() },
                    t(" and "),
                    Inline::Em { text: "this".into() },
                    t("."),
                ],
            }],
        };
        let lines = render_doc(&doc, 80);
        assert_eq!(lines.len(), 1);
        assert_eq!(line_to_string(&lines[0], false), "Answer is 42, see x+y and this.");
        let tones: Vec<Tone> = lines[0].iter().map(|s| s.tone).collect();
        assert!(tones.contains(&Tone::CodeEm) && tones.contains(&Tone::Code) && tones.contains(&Tone::Em));
        // Glued "42," stays together even at a width that would otherwise split it.
        let narrow = plain(&render_doc(&doc, 20));
        assert!(narrow.iter().any(|l| l.contains("42,")), "{narrow:?}");
        // Colored output contains escapes, plain output none.
        assert!(line_to_string(&lines[0], true).contains('\u{1b}'));
    }

    #[test]
    fn headings_code_lists_links_rules() {
        let doc = Doc {
            blocks: vec![
                Block::Heading { level: 2, inlines: vec![t("--- Day 1: Test ---")] },
                Block::Code { text: "1 2\n3 4\n".into() },
                Block::List {
                    ordered: false,
                    items: vec![vec![t("alpha beta gamma delta epsilon zeta eta theta")], vec![t("two")]],
                },
                Block::Para { inlines: vec![Inline::Link { text: "site".into(), url: "https://example.com/".into() }] },
                Block::Rule,
            ],
        };
        let lines = render_doc(&doc, 24);
        assert!(lines[0].iter().all(|s| s.tone == Tone::Heading || s.text.trim().is_empty()));
        let p = plain(&lines);
        assert_eq!(p[0], "--- Day 1: Test ---");
        assert_eq!(p[2], "  │ 1 2");
        assert_eq!(p[3], "  │ 3 4");
        assert!(p[5].starts_with("  • alpha"));
        assert!(p[6].starts_with("    "), "continuation indented: {p:?}");
        assert!(p.iter().any(|l| l == "  • two"));
        // At width 24 the URL wraps onto its own line.
        assert!(p.join("\n").contains("site\n(https://example.com/)"), "{p:?}");
        assert!(p.last().unwrap().starts_with('─'));
        let link = lines.iter().flatten().find(|s| s.text == "site").unwrap();
        assert_eq!(link.tone, Tone::Link);
    }

    #[test]
    fn ordered_list_numbers() {
        let doc = Doc { blocks: vec![Block::List { ordered: true, items: vec![vec![t("a")], vec![t("b")]] }] };
        assert_eq!(plain(&render_doc(&doc, 80)), vec!["  1. a", "  2. b"]);
    }
}
