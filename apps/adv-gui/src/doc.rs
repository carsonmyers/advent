//! Rendering of puzzle descriptions ([`adv_core::doc::Doc`]) with egui rich text.
//!
//! Inline runs are grouped into "segments": consecutive text/em/code runs become one wrapped
//! [`LayoutJob`]; links are drawn with `ui.hyperlink_to` in between. Code blocks get a frame.

use adv_core::doc::{Block, Doc, Inline};
use egui::text::{LayoutJob, TextFormat};
use egui::{Color32, FontId, RichText, TextStyle, Ui};

/// One piece of a paragraph: a styled text job or a link.
#[derive(Debug, Clone, PartialEq)]
pub enum Segment {
    /// `(text, style)` runs laid out together.
    Runs(Vec<(String, RunStyle)>),
    Link {
        text: String,
        url: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunStyle {
    Plain,
    Em,
    Code,
    CodeEm,
}

/// Group inlines into segments (pure).
pub fn segments(inlines: &[Inline]) -> Vec<Segment> {
    let mut out: Vec<Segment> = Vec::new();
    let push = |text: &str, style: RunStyle, out: &mut Vec<Segment>| {
        if let Some(Segment::Runs(runs)) = out.last_mut() {
            runs.push((text.to_string(), style));
        } else {
            out.push(Segment::Runs(vec![(text.to_string(), style)]));
        }
    };
    for i in inlines {
        match i {
            Inline::Text { text } => push(text, RunStyle::Plain, &mut out),
            Inline::Em { text } => push(text, RunStyle::Em, &mut out),
            Inline::Code { text } => push(text, RunStyle::Code, &mut out),
            Inline::CodeEm { text } => push(text, RunStyle::CodeEm, &mut out),
            Inline::Link { text, url } => out.push(Segment::Link { text: text.clone(), url: url.clone() }),
        }
    }
    out
}

fn format_for(ui: &Ui, style: RunStyle, size: Option<f32>) -> TextFormat {
    let v = ui.visuals();
    let body = TextStyle::Body.resolve(ui.style());
    let mono = TextStyle::Monospace.resolve(ui.style());
    let size_body = size.unwrap_or(body.size);
    let em = em_color(ui);
    match style {
        RunStyle::Plain => TextFormat::simple(FontId::new(size_body, body.family), v.text_color()),
        RunStyle::Em => TextFormat { color: em, ..TextFormat::simple(FontId::new(size_body, body.family), em) },
        RunStyle::Code => TextFormat {
            background: v.code_bg_color,
            ..TextFormat::simple(FontId::new(mono.size, mono.family), v.text_color())
        },
        RunStyle::CodeEm => {
            TextFormat { background: v.code_bg_color, ..TextFormat::simple(FontId::new(mono.size, mono.family), em) }
        }
    }
}

/// Color used for `<em>` (AoC's highlighted facts and answers).
pub fn em_color(ui: &Ui) -> Color32 {
    if ui.visuals().dark_mode { Color32::from_rgb(255, 255, 140) } else { Color32::from_rgb(150, 100, 0) }
}

fn inlines_ui(ui: &mut Ui, inlines: &[Inline], size: Option<f32>) {
    let segs = segments(inlines);
    // Fast path: no links → a single wrapped label.
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        for seg in segs {
            match seg {
                Segment::Runs(runs) => {
                    let mut job = LayoutJob::default();
                    for (text, style) in runs {
                        job.append(&text, 0.0, format_for(ui, style, size));
                    }
                    job.wrap.max_width = ui.available_width();
                    ui.label(job);
                }
                Segment::Link { text, url } => {
                    ui.hyperlink_to(text, url);
                }
            }
        }
    });
}

/// Draw a whole document.
pub fn doc_ui(ui: &mut Ui, doc: &Doc) {
    for b in &doc.blocks {
        match b {
            Block::Heading { level, inlines } => {
                let size = match level {
                    1 => 20.0,
                    2 => 17.0,
                    _ => 15.0,
                };
                ui.add_space(4.0);
                inlines_ui(ui, inlines, Some(size));
                ui.add_space(2.0);
            }
            Block::Para { inlines } => {
                inlines_ui(ui, inlines, None);
                ui.add_space(6.0);
            }
            Block::Code { text } => {
                egui::Frame::group(ui.style()).fill(ui.visuals().code_bg_color).show(ui, |ui| {
                    ui.add(
                        egui::Label::new(RichText::new(text.trim_end_matches('\n')).monospace())
                            .wrap_mode(egui::TextWrapMode::Extend),
                    );
                });
                ui.add_space(6.0);
            }
            Block::List { ordered, items } => {
                for (n, it) in items.iter().enumerate() {
                    ui.horizontal(|ui| {
                        ui.label(if *ordered { format!("{}.", n + 1) } else { "•".into() });
                        ui.vertical(|ui| inlines_ui(ui, it, None));
                    });
                }
                ui.add_space(6.0);
            }
            Block::Rule => {
                ui.separator();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_runs_around_links() {
        let inl = vec![
            Inline::Text { text: "a ".into() },
            Inline::Em { text: "b".into() },
            Inline::Link { text: "l".into(), url: "u".into() },
            Inline::Code { text: "c".into() },
            Inline::CodeEm { text: "d".into() },
        ];
        let s = segments(&inl);
        assert_eq!(s.len(), 3);
        assert_eq!(s[0], Segment::Runs(vec![("a ".into(), RunStyle::Plain), ("b".into(), RunStyle::Em)]));
        assert_eq!(s[1], Segment::Link { text: "l".into(), url: "u".into() });
        assert_eq!(s[2], Segment::Runs(vec![("c".into(), RunStyle::Code), ("d".into(), RunStyle::CodeEm)]));
        assert!(segments(&[]).is_empty());
    }

    #[test]
    fn renders_headless() {
        let doc = Doc {
            blocks: vec![
                Block::Heading { level: 2, inlines: vec![Inline::Text { text: "--- Day 1 ---".into() }] },
                Block::Para {
                    inlines: vec![
                        Inline::Text { text: "Answer is ".into() },
                        Inline::CodeEm { text: "42".into() },
                        Inline::Link { text: "here".into(), url: "https://example.invalid".into() },
                    ],
                },
                Block::Code { text: "1\n2\n".into() },
                Block::List { ordered: true, items: vec![vec![Inline::Text { text: "item".into() }]] },
                Block::Rule,
            ],
        };
        let ctx = egui::Context::default();
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| doc_ui(ui, &doc));
        out.textures_delta.clear();
        let texts = crate::shape_texts(&out.shapes);
        for needle in ["--- Day 1 ---", "42", "here", "item", "1\n2"] {
            assert!(texts.iter().any(|t| t.contains(needle)), "{needle} missing in {texts:?}");
        }
    }
}
