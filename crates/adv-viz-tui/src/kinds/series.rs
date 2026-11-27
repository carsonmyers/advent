use super::downcast;
use crate::util::{dim, draw_str, notice, truncate};
use crate::{TuiCtx, TuiRenderer, style_color};
use adv_protocol::views::kinds;
use adv_viz::ViewState;
use adv_viz::primitives::SeriesState;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::symbols::Marker;
use ratatui::widgets::{Axis, Chart, Dataset, GraphType, Sparkline, Widget};

/// `series`.
///
/// When the area is at least 20×6, a line [`Chart`] shows every series against its index.
/// Colors come from `style_color(name)`, the legend is in the top right, and the axes are
/// labelled with min and max. A series with more points than the chart has braille dots is
/// reduced to min/max per bucket, so spikes stay visible.
///
/// Smaller areas get one [`Sparkline`] row per series: a name column, then the last
/// `width` values scaled to the series' own min..max.
pub struct SeriesRenderer;

fn fmt_num(v: f64) -> String {
    if v.fract() == 0.0 && v.abs() < 1e15 { format!("{v:.0}") } else { format!("{v:.3}") }
}

/// Min/max bucket downsampling to at most ~`max_points` points.
pub fn downsample(data: &[f64], max_points: usize) -> Vec<(f64, f64)> {
    let max_points = max_points.max(2);
    if data.len() <= max_points {
        return data.iter().enumerate().map(|(i, &v)| (i as f64, v)).collect();
    }
    let buckets = max_points / 2;
    let size = data.len().div_ceil(buckets);
    let mut out = Vec::with_capacity(buckets * 2);
    for (b, chunk) in data.chunks(size).enumerate() {
        let base = b * size;
        let (mut lo, mut hi) = (0usize, 0usize);
        for (i, &v) in chunk.iter().enumerate() {
            if v < chunk[lo] {
                lo = i;
            }
            if v > chunk[hi] {
                hi = i;
            }
        }
        let (a, z) = if lo <= hi { (lo, hi) } else { (hi, lo) };
        out.push(((base + a) as f64, chunk[a]));
        if z != a {
            out.push(((base + z) as f64, chunk[z]));
        }
    }
    out
}

impl TuiRenderer for SeriesRenderer {
    fn kind(&self) -> &'static str {
        kinds::SERIES
    }
    fn render(&self, state: &dyn ViewState, area: Rect, buf: &mut Buffer, _ctx: &mut TuiCtx) {
        let area = area.intersection(buf.area);
        if area.is_empty() {
            return;
        }
        let Some(s) = downcast!(state, SeriesState, area, buf) else { return };
        if s.is_empty() || s.max_len() == 0 {
            notice(buf, area, "(no data)");
            return;
        }
        if area.width >= 20 && area.height >= 6 {
            let max_pts = area.width as usize * 2;
            let points: Vec<(&str, Vec<(f64, f64)>)> = s.iter().map(|(n, d)| (n, downsample(d, max_pts))).collect();
            let datasets = points
                .iter()
                .map(|(n, p)| {
                    Dataset::default()
                        .name(n.to_string())
                        .marker(Marker::Braille)
                        .graph_type(GraphType::Line)
                        .style(Style::new().fg(style_color(n)))
                        .data(p)
                })
                .collect();
            let xmax = (s.max_len().saturating_sub(1)).max(1) as f64;
            let (mut lo, mut hi) = s.y_range().unwrap_or((0.0, 1.0));
            if !(lo.is_finite() && hi.is_finite()) {
                (lo, hi) = (0.0, 1.0);
            }
            if hi <= lo {
                (lo, hi) = (lo - 1.0, hi + 1.0);
            }
            let chart = Chart::new(datasets)
                .x_axis(Axis::default().style(dim()).bounds([0.0, xmax]).labels([fmt_num(0.0), fmt_num(xmax)]))
                .y_axis(Axis::default().style(dim()).bounds([lo, hi]).labels([fmt_num(lo), fmt_num(hi)]));
            chart.render(area, buf);
        } else {
            let name_w = s.names().map(str::len).max().unwrap_or(0).min(area.width as usize / 3) as u16;
            for (row, (name, data)) in s.iter().take(area.height as usize).enumerate() {
                let y = area.y + row as u16;
                let color = style_color(name);
                draw_str(buf, area.x, y, name_w, truncate(name, name_w as usize), Style::new().fg(color));
                let sw = area.width.saturating_sub(name_w + 1);
                if sw == 0 {
                    continue;
                }
                let tail = &data[data.len().saturating_sub(sw as usize)..];
                let lo = tail.iter().copied().fold(f64::INFINITY, f64::min);
                let hi = tail.iter().copied().fold(f64::NEG_INFINITY, f64::max);
                let span = if hi > lo { hi - lo } else { 1.0 };
                let vals: Vec<u64> = tail
                    .iter()
                    .map(|&v| if v.is_finite() { (((v - lo) / span) * 1000.0) as u64 + 1 } else { 0 })
                    .collect();
                Sparkline::default()
                    .data(vals)
                    .max(1001)
                    .style(Style::new().fg(color))
                    .render(Rect::new(area.x + name_w + 1, y, sw, 1), buf);
            }
        }
    }
}
