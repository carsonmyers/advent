//! Helper widgets for the TUI app.

use crate::style_color;
use crate::util::{dim, draw_spans, str_width};
use adv_viz::Scene;
use adv_viz::primitives::display_value;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::Span;
use ratatui::widgets::Widget;
use serde_json::Value;

/// One-line timeline scrubber:
///
/// ```text
/// ▶ 12/40 ━━━━━━━━━━●──────┆─────── phase 2
/// ```
/// * `▶` while playing, `⏸` when paused.
/// * The counter is 1-based: frame `current + 1` of `len`.
/// * The track shows progress with `━`, the position with `●`, and labelled frames as `┆`.
/// * After the track comes the label of the newest labelled frame at or before `current`.
///
/// `labels` lists labelled frames as `(frame index, label)`, sorted by index, for example
/// built from `Timeline::frames()`. A zero `len` draws `no frames`.
#[derive(Debug, Clone, Copy, Default)]
pub struct TimelineBar<'a> {
    pub len: usize,
    pub current: usize,
    pub playing: bool,
    pub labels: &'a [(usize, &'a str)],
}

impl Widget for TimelineBar<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let area = area.intersection(buf.area);
        if area.is_empty() {
            return;
        }
        let (x, y, w) = (area.x, area.y, area.width);
        let icon = if self.playing { "▶ " } else { "⏸ " };
        let icon_style = Style::new().fg(style_color("current")).add_modifier(Modifier::BOLD);
        if self.len == 0 {
            draw_spans(buf, x, y, w, 0, &[Span::styled(icon, icon_style), Span::styled("no frames", dim())]);
            return;
        }
        let cur = self.current.min(self.len - 1);
        let counter = format!("{}/{} ", cur + 1, self.len);
        let label = self.labels.iter().rev().find(|(i, _)| *i <= cur).map(|(_, l)| *l).unwrap_or("");
        let head = str_width(icon) + str_width(&counter);
        let label_w = if label.is_empty() { 0 } else { (str_width(label) + 1).min(w as usize / 3) };
        let track = (w as usize).saturating_sub(head + label_w);
        let mut spans = vec![Span::styled(icon, icon_style), Span::raw(counter)];
        if track > 0 {
            let pos_of = |i: usize| if self.len <= 1 { 0 } else { i * (track - 1) / (self.len - 1) };
            let pos = pos_of(cur);
            let mut marks = vec![false; track];
            for &(i, _) in self.labels {
                if i < self.len {
                    marks[pos_of(i)] = true;
                }
            }
            let mut done = String::new();
            let mut todo = String::new();
            for (i, &m) in marks.iter().enumerate() {
                if i < pos {
                    done.push(if m { '┿' } else { '━' });
                } else if i > pos {
                    todo.push(if m { '┆' } else { '─' });
                }
            }
            spans.push(Span::styled(done, Style::new().fg(style_color("frontier"))));
            spans.push(Span::styled("●", icon_style));
            spans.push(Span::styled(todo, dim()));
        }
        if label_w > 0 {
            spans.push(Span::raw(" "));
            spans.push(Span::styled(label, Style::new().add_modifier(Modifier::ITALIC)));
        }
        draw_spans(buf, x, y, w, 0, &spans);
    }
}

/// One-line bar of watched values and progress. The values come first, as `name value`
/// pairs separated by `│`, with names dim and values bold. Progress is right-aligned as
/// `label done/total ▕████░░░░▏ 40%`, or `label done` without a total. Values that don't fit
/// are cut off.
#[derive(Debug, Clone, Default)]
pub struct ValuesBar<'a> {
    pub values: Vec<(&'a str, &'a Value)>,
    pub progress: Option<(u64, Option<u64>, Option<&'a str>)>,
}

impl<'a> ValuesBar<'a> {
    pub fn from_scene(scene: &'a Scene) -> Self {
        Self {
            values: scene.values.iter().map(|(k, v)| (k.as_str(), v)).collect(),
            progress: scene.progress.as_ref().map(|(d, t, l)| (*d, *t, l.as_deref())),
        }
    }
}

impl Widget for ValuesBar<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let area = area.intersection(buf.area);
        if area.is_empty() {
            return;
        }
        let mut right = String::new();
        let mut gauge = String::new();
        let mut pct = String::new();
        if let Some((done, total, label)) = self.progress {
            if let Some(l) = label {
                right.push_str(l);
                right.push(' ');
            }
            match total {
                Some(t) if t > 0 => {
                    right.push_str(&format!("{done}/{t} "));
                    let frac = (done as f64 / t as f64).clamp(0.0, 1.0);
                    let filled = (frac * 10.0).round() as usize;
                    gauge = format!("▕{}{}▏", "█".repeat(filled), "░".repeat(10 - filled));
                    pct = format!(" {:.0}%", frac * 100.0);
                }
                _ => right.push_str(&done.to_string()),
            }
        }
        let right_w = (str_width(&right) + str_width(&gauge) + str_width(&pct)) as u16;
        let left_w = if right_w > 0 { area.width.saturating_sub(right_w + 1) } else { area.width };
        let mut spans = Vec::new();
        for (i, (k, v)) in self.values.iter().enumerate() {
            if i > 0 {
                spans.push(Span::styled(" │ ", dim()));
            }
            spans.push(Span::styled(format!("{k} "), Style::new().fg(Color::Gray)));
            spans.push(Span::styled(display_value(v).into_owned(), Style::new().add_modifier(Modifier::BOLD)));
        }
        draw_spans(buf, area.x, area.y, left_w, 0, &spans);
        if right_w > 0 && right_w <= area.width {
            let rx = area.right() - right_w;
            draw_spans(
                buf,
                rx,
                area.y,
                right_w,
                0,
                &[
                    Span::styled(right, Style::new().fg(Color::Gray)),
                    Span::styled(gauge, Style::new().fg(style_color("good"))),
                    Span::raw(pct),
                ],
            );
        }
    }
}
