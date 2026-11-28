//! Drawing: `draw(frame, &mut App, &dyn CoreView)`. Reads the [`App`] snapshots and borrows
//! scenes/logs from the engine through [`CoreView`]. The only state it writes back is render
//! bookkeeping: clamped scroll offsets, `TuiCtx`s, the visible view ids and mouse [`Hits`].

use crate::app::{App, Focus, Hits, RunSummary, TabState, View};
use crate::doc::render_doc;
use crate::list::{self, RowKey};
use crate::modal::{Modal, SCAFFOLD_FIELDS};
use adv_app::days;
use adv_app::{AppCore, InputKindKey, LogLine, ProgressStatus, RunKey, RunRecord, Scene};
use adv_core::PartRef;
use adv_core::run::RunStatus;
use adv_core::verdict::Verdict;
use adv_protocol::LogLevel;
use adv_viz_tui::{FOCUS_COLOR, TimelineBar};
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Clear, Paragraph, Wrap};
use std::time::Duration;

/// Read access to engine data that is too big to snapshot (scenes, logs).
pub trait CoreView {
    /// Call `f` with the scene of a run (`frame = None` = live). Returns false when the run or
    /// the frame does not exist.
    fn scene(&self, part: &PartRef, key: &RunKey, frame: Option<usize>, f: &mut dyn FnMut(&Scene)) -> bool;
    /// Call `f` with a run record (for its logs). Returns false when there is no such run.
    fn record(&self, part: &PartRef, key: &RunKey, f: &mut dyn FnMut(&RunRecord)) -> bool;
}

impl CoreView for AppCore {
    fn scene(&self, part: &PartRef, key: &RunKey, frame: Option<usize>, f: &mut dyn FnMut(&Scene)) -> bool {
        self.with_scene(part, key, frame, |s| f(s)).is_some()
    }
    fn record(&self, part: &PartRef, key: &RunKey, f: &mut dyn FnMut(&RunRecord)) -> bool {
        self.with_session(&part.puzzle, |s| s.run(part.part, key).map(&mut *f).is_some()).unwrap_or(false)
    }
}

/// Key hints and descriptions, shown by the help overlay (and documented in GUIDE.md).
pub const HELP: &[(&str, &str)] = &[
    ("Puzzle list", ""),
    ("↑/↓ j/k PgUp/PgDn", "move"),
    ("Enter", "open the day + run its part's samples · solution row: pick + run"),
    ("→/← l/h", "expand / collapse a day with several solutions"),
    ("< / >", "older / newer year (or click ◂ ▸)"),
    ("y", "year picker: type to filter, ↑↓ PgUp/PgDn Home/End, Enter show"),
    ("u / F5", "refresh the shown year (stars, new puzzles; or click ⟳)"),
    ("L", "private leaderboards of the shown year: ←→ board, < > year, u refresh, j join"),
    ("Tabs & views", ""),
    ("Tab / Shift-Tab", "focus pane / next · previous view"),
    ("1 2 3 4", "Description · Output · Log · Runs"),
    ("Esc", "focus the puzzle list"),
    ("Ctrl-← / Ctrl-→", "previous / next tab"),
    ("w", "close tab"),
    ("Runs", ""),
    ("Enter / r", "run samples of the selected part"),
    ("R", "run the real input"),
    ("S", "submit the latest real answer (confirm)"),
    ("p", "pick the solution (when several)"),
    ("t / i / I", "switch part / next · previous input"),
    ("f", "fetch description + input"),
    ("n", "new solution from a template"),
    ("Output", ""),
    ("← → [ ]", "scrub frames"),
    ("Home / End", "first frame / follow live"),
    ("space  + -", "play · pause  /  speed"),
    ("c / v", "compact grids / focus next view"),
    ("↑↓ PgUp/PgDn Shift-←→", "scroll the focused view (wheel too)"),
    ("Runs view", ""),
    ("e / a", "edit / add sample (parts: Space toggles, Tab next field)"),
    ("x / Delete", "remove the sample from this part (yours: confirm)"),
    ("X", "reset to the fetched samples (confirm; yours are kept)"),
    ("A", "find samples with an LLM (default: the claude CLI, your login)"),
    ("~", "result from before the input was edited (not re-run)"),
    ("Enter", "run the selected sample (or real)"),
    ("", ""),
    ("?", "help    q quit"),
];

fn dim() -> Style {
    Style::new().fg(Color::DarkGray)
}

fn border(focused: bool) -> Style {
    if focused { Style::new().fg(FOCUS_COLOR) } else { Style::new().fg(Color::DarkGray) }
}

/// `(symbol, style)` badge for a verdict.
pub fn badge(v: Option<&Verdict>) -> (&'static str, Style) {
    match v {
        Some(Verdict::Pass) => ("✓", Style::new().fg(Color::Green)),
        Some(Verdict::Fail { .. } | Verdict::KnownWrong { .. }) => ("✗", Style::new().fg(Color::Red)),
        Some(Verdict::Unknown | Verdict::NoAnswer) => ("?", Style::new().fg(Color::Yellow)),
        None => ("·", dim()),
    }
}

fn verdict_text(v: &Verdict) -> String {
    match v {
        Verdict::Pass => "PASS".into(),
        Verdict::Fail { expected } => format!("FAIL (expected {expected})"),
        Verdict::KnownWrong { reason } => format!("KNOWN WRONG ({reason})"),
        Verdict::Unknown => "unknown".into(),
        Verdict::NoAnswer => "no answer".into(),
    }
}

pub fn fmt_duration(d: Duration) -> String {
    let ms = d.as_secs_f64() * 1000.0;
    if ms < 1.0 {
        format!("{}µs", d.as_micros())
    } else if ms < 1000.0 {
        format!("{ms:.0}ms")
    } else {
        format!("{:.2}s", d.as_secs_f64())
    }
}

/// `sample N` = position within the part (`n` is the merged index).
fn input_label(i: &InputKindKey, tab: &TabState, part: u8) -> String {
    match i {
        InputKindKey::Sample(n) => match tab.snap.samples.position_in_part(part, *n) {
            Some(pos) => format!("sample {}", pos + 1),
            None => format!("sample #{n}"),
        },
        InputKindKey::Real => "real".into(),
    }
}

/// Spans describing a run's state (running / verdict / answer / duration).
pub fn run_status_spans(r: Option<&RunSummary>) -> Vec<Span<'static>> {
    let Some(r) = r else {
        return vec![Span::styled("no run yet: r runs the samples, R the real input", dim())];
    };
    if r.running {
        let secs = (chrono::Utc::now() - r.started_at).num_milliseconds().max(0) as f64 / 1000.0;
        return vec![
            Span::styled("● running ", Style::new().fg(Color::Yellow).add_modifier(Modifier::BOLD)),
            Span::raw(format!("{secs:.1}s")),
            Span::styled(format!("  {} frames", r.frames), dim()),
        ];
    }
    let mut spans = Vec::new();
    match r.outcome.as_ref().map(|o| &o.status) {
        Some(RunStatus::BuildFailed) => {
            spans.push(Span::styled("✗ build failed (see Log)", Style::new().fg(Color::Red)))
        }
        Some(RunStatus::TimedOut) => spans.push(Span::styled("✗ timed out", Style::new().fg(Color::Red))),
        Some(RunStatus::Cancelled) => spans.push(Span::styled("cancelled", dim())),
        Some(RunStatus::SpawnFailed(e)) => {
            spans.push(Span::styled(format!("✗ could not start: {e}"), Style::new().fg(Color::Red)))
        }
        Some(RunStatus::Exited { code }) => {
            if let Some(v) = &r.verdict {
                let (sym, st) = badge(Some(v));
                spans.push(Span::styled(format!("{sym} {}", verdict_text(v)), st.add_modifier(Modifier::BOLD)));
            }
            if !matches!(code, Some(0)) {
                let c = code.map_or("signal".to_string(), |c| c.to_string());
                spans.push(Span::styled(format!("  exit {c}"), Style::new().fg(Color::Red)));
            }
        }
        None => spans.push(Span::styled("pending", dim())),
    }
    if let Some(o) = &r.outcome {
        if let Some(a) = &o.answer {
            spans.push(Span::raw("  answer "));
            spans.push(Span::styled(a.clone(), Style::new().add_modifier(Modifier::BOLD)));
        }
        if matches!(o.status, RunStatus::Exited { .. }) {
            spans.push(Span::styled(format!("  {}", fmt_duration(o.duration)), dim()));
        }
    }
    spans
}

/// Draw the whole UI.
pub fn draw(frame: &mut Frame, app: &mut App, core: &dyn CoreView) {
    let area = frame.area();
    app.hits = Hits::default();
    let [main, status] = Layout::vertical([Constraint::Min(1), Constraint::Length(1)]).areas(area);
    let tree_w = (main.width / 3).clamp(24.min(main.width), 44.min(main.width));
    let [left, right] = Layout::horizontal([Constraint::Length(tree_w), Constraint::Min(1)]).areas(main);
    draw_list(frame, left, app);
    draw_pane(frame, right, app, core);
    draw_status(frame, status, app);
    if app.modal.is_some() {
        draw_modal(frame, area, app);
    }
}

/// Truncate `s` to `w` chars, ending in `…` when cut.
fn truncate(s: &str, w: usize) -> String {
    if s.chars().count() <= w {
        return s.to_string();
    }
    if w == 0 {
        return String::new();
    }
    let mut t: String = s.chars().take(w - 1).collect();
    t.push('…');
    t
}

fn span_width(spans: &[Span]) -> usize {
    spans.iter().map(|s| s.content.chars().count()).sum()
}

/// A set's star total: `11★` (yellow), a known zero `0★` (dim) or unknown `?★` (dim).
fn set_stars_span(stars: Option<u32>) -> Span<'static> {
    match stars {
        Some(n) if n > 0 => Span::styled(format!("{n}★"), Style::new().fg(Color::Yellow)),
        Some(n) => Span::styled(format!("{n}★"), dim()),
        None => Span::styled("?★", dim()),
    }
}

/// One-column status marker for a set: the spinner while `Loading`, a red `!` after a failed
/// fetch, else `None`.
fn progress_marker(status: &ProgressStatus, spinner: &'static str) -> Option<Span<'static>> {
    match status {
        ProgressStatus::Loading => {
            Some(Span::styled(spinner, Style::new().fg(Color::Cyan).add_modifier(Modifier::BOLD)))
        }
        ProgressStatus::Failed(_) => Some(Span::styled("!", Style::new().fg(Color::Red).add_modifier(Modifier::BOLD))),
        _ => None,
    }
}

/// The list pane's title over the top border: ` ◂ 2024 ▸  11★ ⟳ `. The stars are `?★` when
/// unknown; the `⟳` refresh button becomes the spinner while the set is `Loading`, and a failed
/// fetch adds a red `!` before it. Records the arrow, label and refresh hit areas.
fn draw_year_title(frame: &mut Frame, area: Rect, app: &mut App) {
    let Some(set) = app.list.set else { return };
    if area.width < 4 {
        return;
    }
    let entry = days::sets(&app.tree).into_iter().find(|e| e.set == set);
    let label = entry.as_ref().map_or_else(|| set.to_string(), |e| e.label.clone());
    let stars = entry.as_ref().and_then(|e| e.stars);
    let status = app.set_progress(set);
    let arrow = |on: bool| if on { Style::new().fg(FOCUS_COLOR).add_modifier(Modifier::BOLD) } else { dim() };
    let (older, newer) = (app.list.neighbour(&app.tree, -1).is_some(), app.list.neighbour(&app.tree, 1).is_some());
    let mut spans = vec![
        Span::raw(" "),
        Span::styled("◂", arrow(older)),
        Span::raw(" "),
        Span::styled(label.clone(), Style::new().add_modifier(Modifier::BOLD)),
        Span::raw(" "),
        Span::styled("▸", arrow(newer)),
        Span::raw("  "),
        set_stars_span(stars),
        Span::raw(" "),
    ];
    let loading = status == ProgressStatus::Loading;
    if let Some(m) = progress_marker(&status, app.spinner()) {
        spans.push(m);
        if !loading {
            spans.push(Span::raw(" "));
        }
    }
    let refresh_x = (area.x + 1).saturating_add(span_width(&spans) as u16);
    if !loading {
        spans.push(Span::styled("⟳", Style::new().fg(FOCUS_COLOR)));
    }
    spans.push(Span::raw(" "));
    let x0 = area.x + 1;
    let max_x = area.right().saturating_sub(1);
    let lw = label.chars().count() as u16;
    let clip = |x: u16, w: u16| (x < max_x).then(|| Rect { x, y: area.y, width: w.min(max_x - x), height: 1 });
    // A little slack around the 1-column arrows makes them easier to hit.
    app.hits.year_prev = clip(x0, 2);
    app.hits.year_label = clip(x0 + 3, lw);
    app.hits.year_next = clip(x0 + 3 + lw, 3);
    app.hits.year_refresh = if loading { None } else { clip(refresh_x, 1) };
    frame.render_widget(Paragraph::new(Line::from(spans)), Rect { x: x0, y: area.y, width: max_x - x0, height: 1 });
}

fn draw_list(frame: &mut Frame, area: Rect, app: &mut App) {
    let focused = app.focus == Focus::Tree && app.modal.is_none();
    let block = Block::bordered()
        .title_bottom(Line::styled(format!(" {} ", app.event_label), dim()))
        .border_style(border(focused));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    app.hits.tree = inner;
    draw_year_title(frame, area, app);
    let status = app.list.set.map(|s| app.set_progress(s)).unwrap_or_default();
    let spinner = app.spinner();
    let h = inner.height as usize;
    let width = inner.width as usize;
    let list = &mut app.list;
    if h == 0 {
        return;
    }
    if list.cursor < list.offset {
        list.offset = list.cursor;
    } else if list.cursor >= list.offset + h {
        list.offset = list.cursor + 1 - h;
    }
    list.offset = list.offset.min(list.rows.len().saturating_sub(h));
    let tabs = &app.tabs;
    let state = app.state.as_ref();
    let mut lines = Vec::new();
    for (i, row) in list.rows.iter().enumerate().skip(list.offset).take(h) {
        let Some(day) = list.days.get(row.day) else { continue };
        let tab = tabs.iter().find(|t| t.id == day.puzzle);
        // One-column gutter with a `›` on the cursor row: visible even where colours and
        // attributes are unavailable (e.g. NO_COLOR).
        let gutter = if i == list.cursor {
            Span::styled("›", Style::new().add_modifier(Modifier::BOLD))
        } else {
            Span::raw(" ")
        };
        let mut spans = vec![gutter];
        match &row.key {
            RowKey::Day(_) => {
                let is_open = tab.is_some();
                let num = Style::new().add_modifier(if is_open { Modifier::BOLD } else { Modifier::empty() });
                spans.push(Span::styled(format!("{:02} ", day.puzzle.puzzle), num));
                if day.locked {
                    spans.push(Span::styled("locked", dim()));
                    for s in &mut spans {
                        s.style = s.style.patch(dim());
                    }
                } else {
                    let parts = day.parts as usize;
                    match day.stars {
                        Some(s) => {
                            let s = s.min(day.parts) as usize;
                            spans.push(Span::styled("★".repeat(s), Style::new().fg(Color::Yellow)));
                            spans.push(Span::styled("☆".repeat(parts - s), dim()));
                        }
                        // Unknown: the spinner while the set loads, else `??`.
                        None if status == ProgressStatus::Loading => {
                            spans.push(Span::styled(format!("{spinner:<parts$}"), Style::new().fg(Color::Cyan)))
                        }
                        None => spans.push(Span::styled("?".repeat(parts), dim())),
                    }
                    // Unread (description not downloaded): a `•` marker (visible without colour)
                    // and the title, if known, in dim italics, else "new".
                    let unread = !day.downloaded;
                    if unread {
                        spans.push(Span::styled(" •", Style::new().fg(Color::Cyan).add_modifier(Modifier::BOLD)));
                    }
                    let mut suffix = Vec::new();
                    if is_open {
                        suffix.push(Span::styled(" ●", Style::new().fg(FOCUS_COLOR)));
                    }
                    if day.parts > 1 {
                        suffix.push(Span::styled(format!(" · p{}", day.part), dim()));
                    }
                    match day.solutions.len() {
                        0 => suffix.push(Span::styled(" · (no solution)", dim())),
                        1 => {
                            let s = &day.solutions[0];
                            suffix.push(Span::raw(format!(" · {}", s.name)));
                            // No badge until the solution has run (a bare `·` read as a dangling separator).
                            if let Some(v) = s.sample_verdict.as_ref() {
                                let (sym, st) = badge(Some(v));
                                suffix.push(Span::styled(format!(" {sym}"), st));
                            }
                        }
                        n => {
                            let arrow = if list.is_expanded(day) { "▾" } else { "▸" };
                            suffix
                                .push(Span::styled(format!(" · {n} solutions {arrow}"), Style::new().fg(Color::Cyan)));
                        }
                    }
                    let title = day.title.as_deref().or(unread.then_some("new"));
                    if let Some(t) = title {
                        let room = width.saturating_sub(span_width(&spans) + span_width(&suffix) + 1);
                        let style = if unread { dim().add_modifier(Modifier::ITALIC) } else { num };
                        if room > 1 {
                            spans.push(Span::styled(format!(" {}", truncate(t, room)), style));
                        }
                    }
                    spans.extend(suffix);
                }
            }
            RowKey::Solution(_, id) => {
                if let Some(s) = day.solutions.iter().find(|s| &s.id == id) {
                    let part = day.puzzle.part(day.part);
                    let selected = match tab {
                        Some(t) => t.snap.selected.get(&day.part) == Some(id),
                        None => state.and_then(|st| st.last_solution_for(&part)) == Some(id),
                    };
                    let name_style = if selected { Style::new().add_modifier(Modifier::BOLD) } else { Style::new() };
                    spans.push(Span::raw("     "));
                    spans.push(Span::styled(s.name.clone(), name_style));
                    if let Some(l) = &s.language {
                        spans.push(Span::styled(format!(" · {l}"), dim()));
                    }
                    if let Some(v) = s.sample_verdict.as_ref() {
                        let (sym, st) = badge(Some(v));
                        spans.push(Span::styled(format!(" {sym}"), st));
                    }
                }
            }
        }
        if i == list.cursor {
            // Reverse video is visible on every terminal colour scheme (a fixed dark RGB background
            // was indistinguishable from Windows Terminal's default background). Patch it into each
            // span: a span's own style would otherwise override a line-level style.
            let cursor = if focused {
                Style::new().add_modifier(Modifier::REVERSED | Modifier::BOLD)
            } else {
                Style::new().add_modifier(Modifier::UNDERLINED)
            };
            for s in &mut spans {
                s.style = s.style.patch(cursor);
            }
        }
        lines.push(Line::from(spans));
    }
    if list.rows.is_empty() {
        lines.push(Line::styled("(nothing discovered yet)", dim()));
    }
    frame.render_widget(Paragraph::new(lines), inner);
}

fn draw_pane(frame: &mut Frame, area: Rect, app: &mut App, core: &dyn CoreView) {
    let focused = app.focus == Focus::Pane && app.modal.is_none();
    let block = Block::bordered().border_style(border(focused));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    app.hits.pane = area;
    if app.tabs.is_empty() {
        let text = vec![
            Line::from(""),
            Line::styled("No puzzle open.", Style::new().add_modifier(Modifier::BOLD)),
            Line::from(""),
            Line::from("Select a day in the list and press Enter to open it; its samples run right away."),
            Line::from("Press n to scaffold a new solution, ? for all keys, q to quit."),
        ];
        frame.render_widget(Paragraph::new(text).wrap(Wrap { trim: false }), inner);
        return;
    }
    if inner.height < 3 {
        return;
    }
    // Tab bar.
    let mut x = inner.x;
    let mut spans = Vec::new();
    for (i, t) in app.tabs.iter().enumerate() {
        let mut label = format!("{} {:02}", t.id.set, t.id.puzzle);
        if let Some(title) = t.snap.title() {
            let short: String = title.chars().take(18).collect();
            label.push(' ');
            label.push_str(&short);
        }
        if t.any_running() {
            label.push_str(" ●");
        }
        let label = format!(" {label} ");
        let w = label.chars().count() as u16;
        let style = if i == app.active {
            Style::new().fg(Color::Black).bg(FOCUS_COLOR).add_modifier(Modifier::BOLD)
        } else {
            Style::new().fg(Color::Gray)
        };
        app.hits.tabs.push((Rect { x, y: inner.y, width: w.min(inner.right().saturating_sub(x)), height: 1 }, i));
        x = x.saturating_add(w + 1);
        spans.push(Span::styled(label, style));
        spans.push(Span::raw(" "));
    }
    frame.render_widget(Paragraph::new(Line::from(spans)), Rect { height: 1, ..inner });
    // View bar.
    let active = app.active.min(app.tabs.len() - 1);
    let view = app.tabs[active].view;
    let mut x = inner.x;
    let mut spans = Vec::new();
    for v in View::ALL {
        let label = format!(" {} {} ", v.index() + 1, v.title());
        let w = label.chars().count() as u16;
        let style = if v == view {
            Style::new().add_modifier(Modifier::BOLD | Modifier::UNDERLINED).fg(Color::White)
        } else {
            dim()
        };
        app.hits.views.push((Rect { x, y: inner.y + 1, width: w, height: 1 }, v));
        x = x.saturating_add(w + 1);
        spans.push(Span::styled(label, style));
        spans.push(Span::raw(" "));
    }
    frame.render_widget(Paragraph::new(Line::from(spans)), Rect { y: inner.y + 1, height: 1, ..inner });
    let content = Rect { y: inner.y + 2, height: inner.height - 2, ..inner };
    app.hits.content = content;
    let pane_focused = focused;
    let App { tabs, hits, tree, tui, state, parts_per_puzzle, .. } = app;
    let tab = &mut tabs[active];
    match view {
        View::Description => draw_description(frame, content, tab, *parts_per_puzzle),
        View::Output => draw_output(frame, content, tab, hits, tree, tui, core, pane_focused),
        View::Log => draw_log(frame, content, tab, core),
        View::Runs => draw_runs(frame, content, tab, hits, tree, state.as_ref()),
    }
}

fn solution_label(tree: &adv_app::TreeModel, part: &PartRef, tab: &TabState) -> (String, usize) {
    let sol = tab.solution_for(part.part);
    let tp = list::find_part(tree, part);
    let n = tp.map_or(0, |p| p.solutions.len());
    let name = match (&sol, tp) {
        (Some(id), Some(p)) => p
            .solutions
            .iter()
            .find(|s| &s.id == id)
            .map(|s| match &s.language {
                Some(l) => format!("{} ({l})", s.name),
                None => s.name.clone(),
            })
            .unwrap_or_else(|| id.0.clone()),
        (Some(id), None) => id.0.clone(),
        (None, _) => "no solution".into(),
    };
    (name, n)
}

#[allow(clippy::too_many_arguments)]
fn draw_output(
    frame: &mut Frame,
    area: Rect,
    tab: &mut TabState,
    hits: &mut Hits,
    tree: &adv_app::TreeModel,
    tui: &adv_viz_tui::TuiRegistry,
    core: &dyn CoreView,
    pane_focused: bool,
) {
    if area.height < 3 {
        return;
    }
    let part = tab.part_ref();
    let key = tab.current_key();
    // Run selector.
    let mut spans = Vec::new();
    let mut x = area.x;
    let mut push = |spans: &mut Vec<Span<'static>>, text: String, style: Style| -> Rect {
        let w = text.chars().count() as u16;
        let r = Rect { x, y: area.y, width: w, height: 1 };
        x = x.saturating_add(w);
        spans.push(Span::styled(text, style));
        r
    };
    let sel = Style::new().fg(Color::Black).bg(Color::Gray).add_modifier(Modifier::BOLD);
    hits.sel_part = Some(push(&mut spans, format!(" part {}/{} ", part.part, tab.snap.visible_parts.max(1)), sel));
    push(&mut spans, " │ ".into(), dim());
    let (name, n) = solution_label(tree, &part, tab);
    let sol_text = if n > 1 { format!("{name} [p: 1 of {n}]") } else { name };
    hits.sel_solution = Some(push(&mut spans, sol_text, Style::new().fg(Color::Cyan)));
    push(&mut spans, " │ ".into(), dim());
    let cur_input = key.as_ref().map(|(_, k)| k.input.clone());
    for input in tab.inputs(part.part) {
        let label = format!(" {} ", input_label(&input, tab, part.part));
        let verdict = key
            .as_ref()
            .and_then(|(p, k)| tab.snap.runs.get(&(*p, RunKey { solution: k.solution.clone(), input: input.clone() })));
        let style = if Some(&input) == cur_input.as_ref() {
            sel
        } else {
            verdict
                .map_or(dim(), |r| if r.running { Style::new().fg(Color::Yellow) } else { badge(r.verdict.as_ref()).1 })
        };
        let r = push(&mut spans, label, style);
        hits.sel_inputs.push((r, input));
    }
    frame.render_widget(Paragraph::new(Line::from(spans)), Rect { height: 1, ..area });
    // Status.
    let run = tab.current_run().cloned();
    frame.render_widget(
        Paragraph::new(Line::from(run_status_spans(run.as_ref()))),
        Rect { y: area.y + 1, height: 1, ..area },
    );
    let scene_area = Rect { y: area.y + 2, height: area.height.saturating_sub(3), ..area };
    let tl_area = Rect { y: area.bottom() - 1, height: 1, ..area };
    let Some((p, k)) = key else {
        frame.render_widget(
            Paragraph::new(Line::styled("No solution for this part yet: press n to scaffold one.", dim())),
            scene_area,
        );
        return;
    };
    let Some(run) = run else {
        frame.render_widget(Paragraph::new(Line::styled("(no run for this input yet)", dim())), scene_area);
        return;
    };
    // Scene.
    let frame_arg = tab.scrub;
    let focused_view = tab.focused_view.clone();
    let compact = tab.compact;
    let mut view_ids = Vec::new();
    let mut empty = false;
    let found = {
        let ctxs = &mut tab.ctxs;
        let buf = frame.buffer_mut();
        core.scene(&id_part(&part, p), &k, frame_arg, &mut |scene: &Scene| {
            view_ids = scene.views.keys().cloned().collect();
            if view_ids.is_empty() && scene.values.is_empty() && scene.progress.is_none() {
                empty = true;
                return;
            }
            let focus = focused_view.clone().or_else(|| view_ids.first().cloned());
            for id in &view_ids {
                let c = ctxs.entry(id.clone()).or_default();
                c.focused = pane_focused && focus.as_ref() == Some(id) && view_ids.len() > 1;
                c.compact = compact;
            }
            tui.render_scene(scene, scene_area, buf, ctxs);
        })
    };
    tab.view_ids = view_ids;
    if tab.focused_view.as_ref().is_some_and(|f| !tab.view_ids.contains(f)) {
        tab.focused_view = None;
    }
    if !found {
        let msg = match frame_arg {
            Some(i) => format!("frame {} is no longer available (thinned); End follows the live frame", i + 1),
            None => "(no scene)".into(),
        };
        frame.render_widget(Paragraph::new(Line::styled(msg, dim())), scene_area);
    } else if empty {
        let msg = if run.running {
            "waiting for output…"
        } else {
            "This run declared no views (run with sample_verbosity ≥ 2 to get the visualization)."
        };
        frame.render_widget(Paragraph::new(Line::styled(msg, dim())), scene_area);
    }
    // Timeline.
    let (len, current) = tab.timeline_pos();
    let labels: Vec<(usize, &str)> = run.labels.iter().map(|(i, l)| (*i, l.as_str())).collect();
    let bar = TimelineBar { len, current, playing: tab.playing, labels: &labels };
    frame.render_widget(bar, tl_area);
    if !tab.following() && run.running {
        let tag = " scrubbed · End = live ";
        let w = tag.chars().count() as u16;
        if tl_area.width > w + 20 {
            let r = Rect { x: tl_area.right() - w, width: w, ..tl_area };
            frame.render_widget(Paragraph::new(Span::styled(tag, Style::new().fg(Color::Black).bg(Color::Yellow))), r);
        }
    }
    hits.timeline = Some(tl_area);
}

fn id_part(part: &PartRef, p: u8) -> PartRef {
    part.puzzle.part(p)
}

fn draw_description(frame: &mut Frame, area: Rect, tab: &mut TabState, ppp: u8) {
    let width = area.width.saturating_sub(1) as usize;
    let mut lines: Vec<Line<'static>> = Vec::new();
    match &tab.snap.description {
        Some(d) => {
            for (i, part) in d.parts.iter().enumerate() {
                if i > 0 {
                    lines.push(Line::from(""));
                }
                lines.extend(render_doc(&part.doc, width));
                if let Some(a) = &part.answer {
                    lines.push(Line::from(""));
                    lines.push(Line::from(vec![
                        Span::styled("✓ Your puzzle answer was ", Style::new().fg(Color::Green)),
                        Span::styled(a.clone(), Style::new().fg(Color::Yellow).add_modifier(Modifier::BOLD)),
                    ]));
                }
            }
            let visible = d.parts.len() as u8;
            if visible < ppp {
                lines.push(Line::from(""));
                lines.push(Line::styled(
                    format!("🔒 Part {} is locked: solve part {visible} to unlock it.", visible + 1),
                    dim().add_modifier(Modifier::ITALIC),
                ));
            }
        }
        None => {
            lines.push(Line::styled(
                if tab.snap.loaded { "No description yet." } else { "Loading…" },
                Style::new().add_modifier(Modifier::BOLD),
            ));
            lines.push(Line::from(""));
            lines.push(Line::from("It is loaded from the cache or fetched when logged in; press f to fetch it."));
            if let Some(e) = &tab.snap.last_error {
                lines.push(Line::styled(e.clone(), Style::new().fg(Color::Red)));
            }
        }
    }
    let max = lines.len().saturating_sub(area.height as usize).min(u16::MAX as usize) as u16;
    tab.desc_scroll = tab.desc_scroll.min(max);
    frame.render_widget(Paragraph::new(lines).scroll((tab.desc_scroll, 0)), area);
}

fn log_line(l: &LogLine) -> Line<'static> {
    match l {
        LogLine::Stdout(s) => Line::raw(s.clone()),
        LogLine::Stderr(s) => Line::styled(s.clone(), Style::new().fg(Color::Red)),
        LogLine::Error(s) => Line::styled(s.clone(), Style::new().fg(Color::Red).add_modifier(Modifier::BOLD)),
        LogLine::Log { level, msg } => {
            let (tag, st) = match level {
                LogLevel::Trace => ("trace", dim()),
                LogLevel::Debug => ("debug", Style::new().fg(Color::Blue)),
                LogLevel::Info => ("info", Style::new().fg(Color::Cyan)),
                LogLevel::Warn => ("warn", Style::new().fg(Color::Yellow)),
                LogLevel::Error => ("error", Style::new().fg(Color::Red)),
            };
            Line::from(vec![Span::styled(format!("[{tag}] "), st), Span::raw(msg.clone())])
        }
    }
}

fn draw_log(frame: &mut Frame, area: Rect, tab: &mut TabState, core: &dyn CoreView) {
    if area.height < 2 {
        return;
    }
    let Some((p, k)) = tab.current_key() else {
        frame.render_widget(Paragraph::new(Line::styled("(no run)", dim())), area);
        return;
    };
    let header = Rect { height: 1, ..area };
    let body = Rect { y: area.y + 1, height: area.height - 1, ..area };
    let h = body.height as usize;
    let mut lines = Vec::new();
    let mut total = 0usize;
    let mut scroll = 0usize;
    let follow = tab.log_scroll;
    let found = core.record(&tab.id.part(p), &k, &mut |r: &RunRecord| {
        total = r.build_log.len() + r.log.len();
        let max = total.saturating_sub(h);
        scroll = follow.map_or(max, |s| (s as usize).min(max));
        for i in scroll..(scroll + h).min(total) {
            lines.push(if i < r.build_log.len() {
                Line::from(vec![Span::styled("build │ ", dim()), Span::styled(r.build_log[i].clone(), dim())])
            } else {
                log_line(&r.log[i - r.build_log.len()])
            });
        }
    });
    let max = total.saturating_sub(h).min(u16::MAX as usize) as u16;
    tab.log_max = max;
    if let Some(s) = tab.log_scroll
        && s >= max
    {
        tab.log_scroll = None;
    }
    let state = if tab.log_scroll.is_none() { "following" } else { "scrolled · End = follow" };
    frame.render_widget(
        Paragraph::new(Line::styled(
            format!("log · part {p} · {} · {total} lines · {state}", input_label(&k.input, tab, p)),
            dim(),
        )),
        header,
    );
    if !found {
        frame.render_widget(Paragraph::new(Line::styled("(no run for this input yet)", dim())), body);
    } else if total == 0 {
        frame.render_widget(Paragraph::new(Line::styled("(empty)", dim())), body);
    } else {
        frame.render_widget(Paragraph::new(lines), body);
    }
}

fn draw_runs(
    frame: &mut Frame,
    area: Rect,
    tab: &mut TabState,
    hits: &mut Hits,
    tree: &adv_app::TreeModel,
    state: Option<&adv_core::state::State>,
) {
    let part = tab.part_ref();
    let (name, _) = solution_label(tree, &part, tab);
    let sol = tab.solution_for(part.part);
    let samples = tab.snap.samples.for_part(part.part);
    tab.runs_cursor = tab.runs_cursor.min(samples.len());
    let mut lines: Vec<Line<'static>> = vec![
        Line::from(vec![
            Span::styled(format!("Part {}", part.part), Style::new().add_modifier(Modifier::BOLD)),
            Span::styled(format!(" (t: switch) · {name}"), dim()),
        ]),
        Line::styled(
            format!("   {:<8}{:<12}{:<14}{:<14}{:<22}{}", "#", "source", "expected", "answer", "verdict", "time"),
            dim(),
        ),
    ];
    let run_of = |input: InputKindKey| {
        sol.as_ref().and_then(|s| tab.snap.runs.get(&(part.part, RunKey { solution: s.clone(), input })))
    };
    let cell = |s: &str, w: usize| {
        let t: String = s.chars().take(w - 1).collect();
        format!("{t:<w$}")
    };
    let row_line = |cursor: bool, label: String, source: &str, expected: String, r: Option<&RunSummary>| {
        let bold = Style::new().add_modifier(Modifier::BOLD);
        let (answer, verdict, time, vstyle, astyle) = match r {
            Some(r) if r.running => {
                ("…".to_string(), "running".to_string(), String::new(), Style::new().fg(Color::Yellow), bold)
            }
            Some(r) => {
                let a = r.outcome.as_ref().and_then(|o| o.answer.clone()).unwrap_or_else(|| "-".into());
                let (sym, st) = badge(r.verdict.as_ref());
                let v = match (&r.verdict, r.outcome.as_ref().map(|o| &o.status)) {
                    (Some(v), _) => format!("{sym} {}", verdict_text(v)),
                    (None, Some(RunStatus::BuildFailed)) => "✗ build failed".into(),
                    (None, Some(RunStatus::TimedOut)) => "✗ timed out".into(),
                    (None, Some(RunStatus::Cancelled)) => "cancelled".into(),
                    (None, Some(RunStatus::SpawnFailed(_))) => "✗ spawn failed".into(),
                    _ => "-".into(),
                };
                let t = r.outcome.as_ref().map(|o| fmt_duration(o.duration)).unwrap_or_default();
                if r.stale {
                    // The input was edited since: an old result, not re-run (`~`, dimmed).
                    (format!("~{a}"), format!("~ {v}"), t, dim(), dim())
                } else {
                    (a, v, t, st, bold)
                }
            }
            None => ("-".into(), "not run".into(), String::new(), dim(), bold),
        };
        let marker = if cursor { "▶ " } else { "  " };
        let mut l = Line::from(vec![
            Span::styled(marker.to_string(), Style::new().fg(FOCUS_COLOR)),
            Span::raw(" "),
            Span::raw(cell(&label, 8)),
            Span::styled(cell(source, 12), dim()),
            Span::raw(cell(&expected, 14)),
            Span::styled(cell(&answer, 14), astyle),
            Span::styled(cell(&verdict, 22), vstyle),
            Span::styled(time, dim()),
        ]);
        if cursor {
            l = l.style(Style::new().bg(Color::DarkGray));
        }
        l
    };
    for (i, s) in samples.iter().enumerate() {
        let source = s.source.label();
        let y = area.y + lines.len() as u16;
        hits.runs_rows.push((Rect { y, height: 1, ..area }, i));
        lines.push(row_line(
            tab.runs_cursor == i,
            format!("{}", i + 1),
            source,
            s.expected.clone().unwrap_or_else(|| "?".into()),
            run_of(InputKindKey::Sample(s.index)),
        ));
    }
    if samples.is_empty() {
        lines.push(Line::styled("   (no samples: press a to add one)", dim()));
    }
    // Real input row + what is known about it.
    let expected = state.map(|s| s.expected_real(&part)).unwrap_or_default();
    let page_answer = tab
        .snap
        .description
        .as_ref()
        .and_then(|d| d.parts.iter().find(|p| p.part == part.part))
        .and_then(|p| p.answer.clone());
    let known = expected.correct.clone().or(page_answer);
    let y = area.y + lines.len() as u16;
    hits.runs_rows.push((Rect { y, height: 1, ..area }, samples.len()));
    lines.push(row_line(
        tab.runs_cursor == samples.len(),
        "real".into(),
        if tab.snap.has_real_input { "fetched" } else { "not fetched" },
        known.clone().unwrap_or_else(|| "?".into()),
        run_of(InputKindKey::Real),
    ));
    lines.push(Line::from(""));
    let mut facts = vec![Span::styled("Known: ", Style::new().add_modifier(Modifier::BOLD))];
    let mut any = false;
    if let Some(k) = &known {
        facts.push(Span::styled(format!("accepted {k}  "), Style::new().fg(Color::Green)));
        any = true;
    }
    if !expected.wrong.is_empty() {
        facts.push(Span::styled(format!("rejected {}  ", expected.wrong.join(", ")), Style::new().fg(Color::Red)));
        any = true;
    }
    if let Some(lo) = expected.lower_exclusive {
        facts.push(Span::raw(format!("> {lo}  ")));
        any = true;
    }
    if let Some(hi) = expected.upper_exclusive {
        facts.push(Span::raw(format!("< {hi}  ")));
        any = true;
    }
    if !any {
        facts.push(Span::styled("nothing submitted yet", dim()));
    }
    lines.push(Line::from(facts));
    lines.push(Line::from(""));
    lines.push(Line::styled("Enter run · e edit · a add · x remove · R real · S submit", dim()));
    frame.render_widget(Paragraph::new(lines), area);
    hits.runs_rows.retain(|(r, _)| r.y < area.bottom());
}

fn draw_status(frame: &mut Frame, area: Rect, app: &App) {
    let hints = match (&app.modal, app.focus, app.tab().map(|t| t.view)) {
        (Some(_), ..) => "Esc close",
        (None, Focus::Tree, _) => {
            "↑↓ move · Enter open/run · →← solutions · < > year · y years · u refresh · Tab pane · n new · ? help · q quit"
        }
        (None, Focus::Pane, Some(View::Output)) => {
            "←→ scrub · space play · End live · r run · R real · S submit · c compact · ? help"
        }
        (None, Focus::Pane, Some(View::Runs)) => {
            "↑↓ select · Enter run · e edit · a add · A find · x remove · X reset · ? help"
        }
        (None, Focus::Pane, _) => "↑↓ PgUp/PgDn scroll · Tab view · Esc list · ? help",
    };
    let mut spans = Vec::new();
    // A failed progress fetch of the shown year, while the list is focused.
    if app.modal.is_none()
        && app.focus == Focus::Tree
        && let Some(set) = app.list.set
        && let ProgressStatus::Failed(msg) = app.set_progress(set)
    {
        let label = app.tree.sets.iter().find(|s| s.set == set).map_or_else(|| set.to_string(), |s| s.label.clone());
        spans.push(Span::styled(
            format!(" ! {label}: {msg} "),
            Style::new().fg(Color::Red).add_modifier(Modifier::BOLD),
        ));
        spans.push(Span::styled("│ ", dim()));
    }
    if let Some(s) = &app.status {
        let st = if s.error {
            Style::new().fg(Color::Red).add_modifier(Modifier::BOLD)
        } else {
            Style::new().fg(Color::Cyan)
        };
        spans.push(Span::styled(format!(" {} ", s.text), st));
        spans.push(Span::styled("│ ", dim()));
    }
    spans.push(Span::styled(hints, dim()));
    frame.render_widget(Paragraph::new(Line::from(spans)), area);
}

fn centered(area: Rect, w: u16, h: u16) -> Rect {
    let w = w.min(area.width);
    let h = h.min(area.height);
    Rect { x: area.x + (area.width - w) / 2, y: area.y + (area.height - h) / 2, width: w, height: h }
}

fn modal_block(title: &str) -> Block<'static> {
    Block::bordered()
        .title(format!(" {title} "))
        .border_style(Style::new().fg(FOCUS_COLOR).add_modifier(Modifier::BOLD))
}

fn field_line(label: &str, value: String, active: bool) -> Line<'static> {
    let st = if active { Style::new().fg(Color::Black).bg(FOCUS_COLOR) } else { Style::new().fg(Color::White) };
    let cursor = if active { "▏" } else { "" };
    Line::from(vec![Span::styled(format!("{label:>10}: "), dim()), Span::styled(format!("{value}{cursor}"), st)])
}

/// "#2/12" for a board tab, "–" when you aren't on it, "…" before it loads.
fn lb_tab_position(b: &adv_app::BoardView, view: &adv_app::LeaderboardsView) -> String {
    match (b.position(view), &b.data) {
        (Some((rank, n)), _) => format!("#{rank}/{n}"),
        (None, Some(_)) => "–".into(),
        (None, None) if b.error.is_some() => "!".into(),
        (None, None) => "…".into(),
    }
}

/// The leaderboard overlay (`L`): board tabs with your position, freshness, the standings with
/// your row highlighted, and the join field. Writes the clamped board index and scroll back.
fn draw_leaderboards(frame: &mut Frame, area: Rect, app: &mut App) {
    let spinner = app.spinner();
    let now = chrono::Utc::now();
    let view = app.leaderboards.clone();
    let Some(Modal::Leaderboards(m)) = &mut app.modal else { return };
    let rect = centered(area, area.width.saturating_sub(4).min(96), area.height.saturating_sub(2));
    frame.render_widget(Clear, rect);
    let block = modal_block(&format!("Leaderboards · {}", m.set));
    let inner = block.inner(rect);
    frame.render_widget(block, rect);
    if inner.height < 3 || inner.width < 10 {
        return;
    }
    let loading = view.as_ref().is_some_and(|v| v.status == ProgressStatus::Loading);
    let mut head: Vec<Line<'static>> = Vec::new();
    let mut rows: Vec<Line<'static>> = Vec::new();
    let mut me_row = None;
    match view.as_ref().filter(|v| v.set == m.set) {
        None => head.push(Line::styled(format!("{spinner} loading…"), dim())),
        // `Unknown` = the engine hasn't handled the view request yet: about to load.
        Some(v) if !v.listed => head.push(match &v.status {
            ProgressStatus::Loading | ProgressStatus::Unknown => {
                Line::styled(format!("{spinner} loading the leaderboards you are on…"), dim())
            }
            ProgressStatus::Failed(e) => Line::styled(format!("! {e}"), Style::new().fg(Color::Red)),
            _ => Line::styled("Not loaded yet: log in, then press u to refresh.", dim()),
        }),
        Some(v) if v.boards.is_empty() => {
            head.push(Line::raw("You aren't on any private leaderboard yet."));
            head.push(Line::styled("Press j and paste a join code (like 123456-0a1b2c3d) to join one.", dim()));
        }
        Some(v) => {
            m.board = m.board.min(v.boards.len() - 1);
            // Board tabs, with your position on each.
            let mut tabs: Vec<Span<'static>> = Vec::new();
            for (i, b) in v.boards.iter().enumerate() {
                if i > 0 {
                    tabs.push(Span::styled(" │ ", dim()));
                }
                let label = format!("{} {}", truncate(&b.board.name, 28), lb_tab_position(b, v));
                tabs.push(if i == m.board {
                    Span::styled(label, Style::new().fg(Color::Black).bg(FOCUS_COLOR).add_modifier(Modifier::BOLD))
                } else {
                    Span::raw(label)
                });
            }
            head.push(Line::from(tabs));
            let b = &v.boards[m.board];
            // You, and how fresh this is.
            let mut status: Vec<Span<'static>> = vec![Span::styled(
                format!("you: {}", adv_core::leaderboard::position_text(b.position(v))),
                Style::new().add_modifier(Modifier::BOLD),
            )];
            if loading || v.joining {
                status.push(Span::styled(
                    format!("  {spinner} {}", if v.joining { "joining…" } else { "refreshing…" }),
                    dim(),
                ));
            } else if let Some(at) = b.fetched_at {
                let mut s = format!("  updated {} ago", adv_core::leaderboard::short_duration(now - at));
                if let Some(next) = v.next_refresh(now) {
                    s.push_str(&format!(" · next refresh in {}", adv_core::leaderboard::wait_duration(next - now)));
                }
                status.push(Span::styled(s, dim()));
            }
            if let Some(e) = b.error.as_ref().or(match &v.status {
                ProgressStatus::Failed(e) => Some(e),
                _ => None,
            }) {
                status.push(Span::styled(format!("  ! {e}"), Style::new().fg(Color::Red)));
            }
            head.push(Line::from(status));
            head.push(Line::from(""));
            match &b.data {
                None => rows.push(Line::styled(
                    if b.error.is_some() { "no standings available" } else { "loading the standings…" },
                    dim(),
                )),
                Some(data) => {
                    let mine = data.find_me(v.me.as_deref(), v.user.as_deref()).map(|x| x.id.clone());
                    let standings = data.standings();
                    let rank_w = standings.last().map_or(1, |s| s.rank.to_string().len());
                    let score_w = standings.iter().map(|s| s.member.local_score.to_string().len()).max().unwrap_or(1);
                    for (i, s) in standings.iter().enumerate() {
                        let me = mine.as_deref() == Some(s.member.id.as_str());
                        if me {
                            me_row = Some(i);
                        }
                        let text = format!(
                            "{}{:>rank_w$}) {:>score_w$}  ★{:>3}  {}",
                            if me { "›" } else { " " },
                            s.rank,
                            s.member.local_score,
                            s.member.stars,
                            s.member.display_name()
                        );
                        rows.push(if me {
                            Line::styled(text, Style::new().add_modifier(Modifier::REVERSED | Modifier::BOLD))
                        } else {
                            Line::raw(text)
                        });
                    }
                    if standings.is_empty() {
                        rows.push(Line::styled("no members", dim()));
                    }
                }
            }
        }
    }
    let foot = match &m.join {
        Some(code) => field_line("join code", code.clone(), true),
        None => {
            Line::styled("←→ board · ↑↓ PgUp/PgDn scroll · m you · < > year · u refresh · j join · Esc close", dim())
        }
    };
    let body_h = (inner.height as usize).saturating_sub(head.len() + 1);
    let max_scroll = rows.len().saturating_sub(body_h);
    let scroll = match m.scroll {
        Some(s) => s.min(max_scroll),
        // Follow you: keep your row in view, a few rows from the top when possible.
        None => me_row.map_or(0, |r| if r < body_h { 0 } else { r.saturating_sub(body_h / 3) }).min(max_scroll),
    };
    if m.scroll.is_some() {
        m.scroll = Some(scroll);
    }
    let mut lines = head;
    lines.extend(rows.into_iter().skip(scroll).take(body_h));
    let used = lines.len();
    let [body, footer] =
        Layout::vertical([Constraint::Length(used.min(inner.height as usize - 1) as u16), Constraint::Fill(1)])
            .areas(inner);
    frame.render_widget(Paragraph::new(lines), body);
    let footer = Rect { y: footer.y + footer.height.saturating_sub(1), height: 1, ..footer };
    frame.render_widget(Paragraph::new(foot), footer);
}

fn draw_modal(frame: &mut Frame, area: Rect, app: &mut App) {
    if matches!(app.modal, Some(Modal::Years(_))) {
        return draw_year_picker(frame, area, app);
    }
    if matches!(app.modal, Some(Modal::Leaderboards(_))) {
        return draw_leaderboards(frame, area, app);
    }
    let Some(modal) = &app.modal else { return };
    let (title, lines, w, h): (&str, Vec<Line<'static>>, u16, u16) = match modal {
        Modal::Help => {
            let lines: Vec<Line> = HELP
                .iter()
                .map(|(k, d)| {
                    if d.is_empty() {
                        Line::styled(k.to_string(), Style::new().fg(FOCUS_COLOR).add_modifier(Modifier::BOLD))
                    } else {
                        Line::from(vec![
                            Span::styled(format!("  {k:<24}"), Style::new().fg(Color::Cyan)),
                            Span::raw(*d),
                        ])
                    }
                })
                .collect();
            let h = lines.len() as u16 + 2;
            ("Keys", lines, 84, h)
        }
        Modal::Confirm { title, lines, .. } => {
            let mut l: Vec<Line> = lines.iter().map(|s| Line::raw(s.clone())).collect();
            l.push(Line::from(""));
            l.push(Line::from(vec![
                Span::styled(" y ", Style::new().fg(Color::Black).bg(Color::Green)),
                Span::raw(" yes    "),
                Span::styled(" n ", Style::new().fg(Color::Black).bg(Color::Red)),
                Span::raw(" no"),
            ]));
            let h = l.len() as u16 + 2;
            (title.as_str(), l, 64, h)
        }
        Modal::Picker { part, items, cursor } => {
            let mut l = vec![Line::styled(format!("Solution for {} part {}:", part.puzzle, part.part), dim())];
            for (i, (_, label)) in items.iter().enumerate() {
                let sel = i == *cursor;
                l.push(Line::styled(
                    format!("{} {label}", if sel { "▶" } else { " " }),
                    if sel { Style::new().fg(FOCUS_COLOR).add_modifier(Modifier::BOLD) } else { Style::new() },
                ));
            }
            l.push(Line::from(""));
            l.push(Line::styled("↑↓ select · Enter pick (re-runs samples) · Esc cancel", dim()));
            let h = l.len() as u16 + 2;
            ("Pick solution", l, 60, h)
        }
        Modal::Years(_) | Modal::Leaderboards(_) => return,
        Modal::Scaffold(f) => {
            let template = match f.templates.get(f.template) {
                Some(t) => format!("◂ {t} ▸  ({}/{})", f.template + 1, f.templates.len()),
                None => "(none)".into(),
            };
            let location = if f.location.trim().is_empty() { "(default)".to_string() } else { f.location.clone() };
            let values = [template, f.name.clone(), location, f.year.clone(), f.day.clone(), f.parts.clone()];
            let mut l: Vec<Line> = SCAFFOLD_FIELDS
                .iter()
                .zip(values)
                .enumerate()
                .map(|(i, (label, v))| field_line(label, v, i == f.field))
                .collect();
            l.push(Line::from(""));
            if let Some(t) = f.target() {
                l.push(Line::styled(format!("creates {}", t.display()), dim()));
            }
            if let Some(e) = &f.error {
                l.push(Line::styled(e.clone(), Style::new().fg(Color::Red)));
            }
            l.push(Line::styled("Tab/↑↓ field · ←→ template · Enter create · Esc cancel", dim()));
            let h = l.len() as u16 + 2;
            ("New solution", l, 80, h)
        }
        Modal::Login { instructions, token } => {
            let mut l: Vec<Line> = instructions.lines().map(|s| Line::raw(s.to_string())).collect();
            l.push(Line::from(""));
            l.push(field_line("token", "•".repeat(token.chars().count()), true));
            l.push(Line::from(""));
            l.push(Line::styled("Paste the session cookie · Enter log in · Esc cancel", dim()));
            let h = l.len() as u16 + 4;
            ("Log in", l, 90, h)
        }
        Modal::Sample(f) => {
            let mut l = vec![Line::styled(
                format!("{} sample for {}", if f.index.is_some() { "Edit" } else { "New" }, f.part.puzzle),
                dim(),
            )];
            l.push(Line::styled("Input:", Style::new().add_modifier(Modifier::BOLD)));
            let max_rows = (area.height as usize).saturating_sub(10 + f.parts.len()).max(3);
            let start = f.input.row.saturating_sub(max_rows - 1);
            for (r, text) in f.input.lines.iter().enumerate().skip(start).take(max_rows) {
                let mut spans = vec![Span::styled("│ ", dim())];
                if f.field == 0 && r == f.input.row {
                    let (a, b): (String, String) =
                        (text.chars().take(f.input.col).collect(), text.chars().skip(f.input.col).collect());
                    let mut rest = b.chars();
                    let at = rest.next().map_or(" ".to_string(), |c| c.to_string());
                    spans.push(Span::raw(a));
                    spans.push(Span::styled(at, Style::new().add_modifier(Modifier::REVERSED)));
                    spans.push(Span::raw(rest.collect::<String>()));
                } else {
                    spans.push(Span::raw(text.clone()));
                }
                l.push(Line::from(spans));
            }
            l.push(Line::from(""));
            let focus = f.focused_part();
            for (i, p) in f.parts.iter().enumerate() {
                let on_box = focus == Some((i, false));
                let on_answer = focus == Some((i, true));
                let hl = |on: bool| {
                    if on { Style::new().fg(FOCUS_COLOR).add_modifier(Modifier::BOLD) } else { Style::new() }
                };
                let mut spans = vec![
                    Span::styled(if on_box || on_answer { "▶ " } else { "  " }, Style::new().fg(FOCUS_COLOR)),
                    Span::styled(format!("[{}] part {}", if p.on { "x" } else { " " }, p.part), hl(on_box)),
                    Span::styled("   expected: ", if p.on { Style::new() } else { dim() }),
                    Span::styled(p.answer.clone(), if p.on { hl(on_answer) } else { dim() }),
                ];
                if on_answer {
                    spans.push(Span::styled(" ", Style::new().add_modifier(Modifier::REVERSED)));
                }
                l.push(Line::from(spans));
            }
            if let Some(e) = &f.error {
                l.push(Line::styled(e.clone(), Style::new().fg(Color::Red)));
            }
            l.push(Line::from(""));
            l.push(Line::styled(
                "Tab next field · Space toggle part · Ctrl-S save (Enter on a part saves) · Esc cancel",
                dim(),
            ));
            let h = l.len() as u16 + 2;
            ("Sample", l, 80, h)
        }
    };
    let r = centered(area, w, h);
    frame.render_widget(Clear, r);
    let block = modal_block(title);
    let inner = block.inner(r);
    frame.render_widget(block, r);
    frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), inner);
}

/// Rows of the year picker's list for an inner height `h`: one line goes to the filter (when
/// `h >= 2`) and one to the key hint (when `h >= 6`).
fn picker_rows(h: usize) -> (bool, bool, usize) {
    let (filter, hint) = (h >= 2, h >= 6);
    (filter, hint, h.saturating_sub(filter as usize + hint as usize).max(1))
}

/// The year picker: sized to the terminal (not to the number of sets), with a filter line, the
/// rows around the cursor, a key hint when there is room and `a–b of n` on the bottom border.
/// Writes back the scroll offset, the page size and the row hit areas.
fn draw_year_picker(frame: &mut Frame, area: Rect, app: &mut App) {
    let spinner = app.spinner();
    let Some(Modal::Years(p)) = &mut app.modal else { return };
    let vis = p.visible();
    let label_w = p.items.iter().map(|e| e.label.chars().count()).max().unwrap_or(4).clamp(4, 16);
    // Border + filter line + rows + hint line.
    let r = centered(area, 56, (vis.len().max(1) as u16).saturating_add(4).max(6));
    if r.width < 3 || r.height < 3 {
        return;
    }
    let (show_filter, show_hint, rows) = picker_rows(r.height as usize - 2);
    p.page = rows;
    // Keep the cursor visible.
    p.offset = p.offset.min(vis.len().saturating_sub(rows));
    if p.cursor < p.offset {
        p.offset = p.cursor;
    } else if p.cursor >= p.offset + rows {
        p.offset = p.cursor + 1 - rows;
    }
    let indicator = match vis.len() {
        0 => " no match ".to_string(),
        n => format!(" {}–{} of {n} ", p.offset + 1, (p.offset + rows).min(n)),
    };
    frame.render_widget(Clear, r);
    let block = modal_block("Year").title_bottom(Line::styled(indicator, dim()).right_aligned());
    let inner = block.inner(r);
    frame.render_widget(block, r);
    let mut lines = Vec::new();
    if show_filter {
        lines.push(if p.filter.is_empty() {
            Line::styled("type to filter", dim())
        } else {
            Line::from(vec![
                Span::styled("filter: ", dim()),
                Span::styled(format!("{}▏", p.filter), Style::new().fg(FOCUS_COLOR).add_modifier(Modifier::BOLD)),
            ])
        });
    }
    let y0 = inner.y + show_filter as u16;
    for (row, (vi, &ii)) in vis.iter().enumerate().skip(p.offset).take(rows).enumerate() {
        let e = &p.items[ii];
        let sel = vi == p.cursor;
        let st = if sel { Style::new().fg(FOCUS_COLOR).add_modifier(Modifier::BOLD) } else { Style::new() };
        let days = match e.with_solutions {
            0 => "no solutions".to_string(),
            1 => "1 day with solutions".to_string(),
            n => format!("{n} days with solutions"),
        };
        let marker = progress_marker(&e.progress, spinner).unwrap_or_else(|| Span::raw(" "));
        let stars = set_stars_span(e.stars);
        let pad = 5usize.saturating_sub(stars.content.chars().count());
        // The `▶` survives NO_COLOR; reverse video on the label too.
        let label_style = if sel { st.add_modifier(Modifier::REVERSED) } else { st };
        lines.push(Line::from(vec![
            Span::styled(if sel { "▶ " } else { "  " }, st),
            Span::styled(format!("{:<label_w$}", truncate(&e.label, label_w)), label_style),
            Span::raw(" "),
            marker,
            Span::raw(" ".repeat(pad)),
            stars,
            Span::raw("  "),
            Span::styled(days, dim()),
        ]));
        app.hits.year_rows.push((Rect { x: inner.x, y: y0 + row as u16, width: inner.width, height: 1 }, vi));
    }
    if vis.is_empty() {
        lines.push(Line::styled("(no match; Backspace edits the filter)", dim()));
    }
    if show_hint {
        while lines.len() + 1 < inner.height as usize {
            lines.push(Line::from(""));
        }
        lines.push(Line::styled("↑↓ PgUp/PgDn · Enter show · Esc close", dim()));
    }
    frame.render_widget(Paragraph::new(lines), inner);
}
