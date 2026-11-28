//! One dock tab per open puzzle: header, description, samples, output (scene + timeline), log.
//!
//! Everything is read through `AppCore::with_session` / `with_scene` (short locks, no clones of
//! big data). Per-tab UI state lives in [`TabState`]; the tab never sends commands itself but
//! returns [`Action`]s to the app.

use crate::logic::{self, FramePick, LineKind, Playback, RunSummary, SubmitState, Tone};
use crate::modals::SubmitDialog;
use crate::{Action, badge_ui, tone_color};
use adv_app::{AppCore, Command, InputKindKey, PuzzleSession, RunKey, TreeModel, TreePuzzle};
use adv_core::samples::{PartSample, Sample, SampleSource};
use adv_core::{PuzzleId, SolutionId};
use adv_viz_egui::{EguiCtx, EguiRegistry, timeline_ui};
use egui::{RichText, Ui};
use std::collections::BTreeMap;

/// The sample being edited (for the tab's current part).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SampleEditor {
    /// Merged-list index; `None` = a new sample (Save adds it).
    pub index: Option<usize>,
    pub input: String,
    /// This part's expected answer.
    pub expected: String,
    /// The sample's whole part → answer map (other parts are kept as they are).
    pub parts: BTreeMap<u8, String>,
}

impl SampleEditor {
    pub fn from_sample(index: usize, s: &Sample, part: u8) -> Self {
        Self {
            index: Some(index),
            input: s.input.clone(),
            expected: s.expected.get(&part).cloned().unwrap_or_default(),
            parts: s.expected.clone(),
        }
    }

    /// The sample to store with `SetSample`: this part's answer (`""` = unknown) plus the others.
    pub fn sample(&self, part: u8) -> Sample {
        let mut expected = self.parts.clone();
        expected.insert(part, self.expected.trim().to_string());
        Sample { input: self.input.clone(), expected, source: SampleSource::User, replaces: None }
    }
}

/// Per-tab UI state.
pub struct TabState {
    pub id: PuzzleId,
    pub part: u8,
    part_initialized: bool,
    /// The user picked `part` in the part selector; until then the tab follows the puzzle's
    /// current part ([`adv_app::days::current_part`]), e.g. moving on to part 2 once part 1 is solved.
    part_picked: bool,
    pub show_desc: bool,
    pub show_log: bool,
    /// The run shown in the output area.
    pub run_sel: Option<RunKey>,
    /// Track the latest run automatically (see [`logic::choose_run`]).
    pub run_auto: bool,
    pub playback: Playback,
    /// One `EguiCtx` per view id (salt `"<session>/<view>"`).
    pub ctxs: BTreeMap<String, EguiCtx>,
    pub editor: Option<SampleEditor>,
}

impl TabState {
    pub fn new(id: PuzzleId) -> Self {
        Self {
            id,
            part: 1,
            part_initialized: false,
            part_picked: false,
            show_desc: true,
            show_log: true,
            run_sel: None,
            run_auto: true,
            playback: Playback::default(),
            ctxs: BTreeMap::new(),
            editor: None,
        }
    }

    /// The part this tab shows, once it has chosen one: the left list's row follows it.
    pub fn list_part(&self) -> Option<u8> {
        self.part_initialized.then_some(self.part)
    }

    fn set_part(&mut self, part: u8) {
        if self.part != part {
            self.part = part;
            self.run_sel = None;
            self.run_auto = true;
            self.editor = None;
        }
    }
}

/// Small copy of what the tab needs from the session, taken under one short lock.
struct Snap {
    title: Option<String>,
    visible_parts: u8,
    selected: BTreeMap<u8, SolutionId>,
    /// The part's samples, each with the whole merged sample (for the editor).
    samples: Vec<(PartSample, Sample)>,
    /// Merged indices of `samples` (for "sample N" labels).
    indices: Vec<usize>,
    runs: Vec<RunSummary>,
    last_error: Option<String>,
    accepted: Option<String>,
    has_description: bool,
}

fn summarize(s: &PuzzleSession, part: u8) -> Snap {
    let runs = s
        .runs_for(part)
        .map(|r| RunSummary {
            key: r.key.clone(),
            running: r.running,
            outcome: r.outcome.clone(),
            verdict: r.verdict.clone(),
            started_at: r.started_at.timestamp_millis(),
        })
        .collect();
    Snap {
        title: s.description.as_ref().map(|d| d.title.clone()),
        visible_parts: s.visible_parts(),
        selected: s.selected.clone(),
        samples: s
            .samples
            .for_part(part)
            .into_iter()
            .map(|p| (p.clone(), s.samples.samples[p.index].clone()))
            .collect(),
        indices: s.samples.for_part(part).iter().map(|p| p.index).collect(),
        runs,
        last_error: s.last_error.clone(),
        accepted: s
            .description
            .as_ref()
            .and_then(|d| d.parts.iter().find(|p| p.part == part))
            .and_then(|p| p.answer.clone()),
        has_description: s.description.is_some(),
    }
}

/// Inputs shared by all tabs this frame.
pub struct TabCtx<'a> {
    pub core: &'a AppCore,
    pub registry: &'a EguiRegistry,
    pub tree: &'a TreeModel,
    pub actions: &'a mut Vec<Action>,
}

fn find_puzzle<'t>(tree: &'t TreeModel, id: &PuzzleId) -> Option<&'t TreePuzzle> {
    tree.sets.iter().filter(|s| s.set == id.set).flat_map(|s| s.puzzles.iter()).find(|p| &p.id == id)
}

/// Tab title for the dock.
pub fn tab_title(tree: &TreeModel, id: &PuzzleId) -> String {
    match find_puzzle(tree, id).and_then(|p| p.title.clone()) {
        Some(t) => format!("{} · {}: {t}", id.set, id.puzzle),
        None => format!("{} · day {}", id.set, id.puzzle),
    }
}

/// Draw one puzzle tab.
pub fn tab_ui(ui: &mut Ui, tab: &mut TabState, cx: &mut TabCtx<'_>) {
    let core = cx.core;
    let id = tab.id.clone();
    let Some(mut snap) = core.with_session(&id, |s| summarize(s, tab.part)) else {
        ui.weak("This puzzle is not open (it may be loading or was closed).");
        return;
    };
    let tree_p = find_puzzle(cx.tree, &id);
    let solved = |p: u8| tree_p.and_then(|t| t.parts.iter().find(|x| x.part.part == p)).is_some_and(|x| x.solved);
    // Follow the puzzle's current part (first unsolved, else the last) until the user picks one.
    if !tab.part_picked && (tree_p.is_some() || snap.has_description) {
        tab.part_initialized = true;
        let p = tree_p.map(adv_app::days::current_part).unwrap_or(1);
        if p != tab.part {
            tab.set_part(p);
            snap = core.with_session(&id, |s| summarize(s, tab.part)).unwrap_or(snap);
        }
    }
    let part_ref = id.part(tab.part);
    let selected_sol = snap.selected.get(&tab.part).cloned();

    // Which run the output area shows.
    tab.run_sel =
        logic::choose_run(&snap.runs, selected_sol.as_ref().map(|s| s.0.as_str()), tab.run_sel.as_ref(), tab.run_auto);
    let shown = tab.run_sel.as_ref().and_then(|k| snap.runs.iter().find(|r| &r.key == k)).cloned();
    let real = selected_sol
        .as_ref()
        .and_then(|sol| snap.runs.iter().find(|r| &r.key.solution == sol && r.key.input == InputKindKey::Real));
    let submit = logic::submit_state(real, solved(tab.part));

    // ---------------------------------------------------------------- header
    egui::Panel::top(("tab-header", id.set, id.puzzle)).resizable(false).show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            let title = snap.title.clone().unwrap_or_else(|| format!("Day {}", id.puzzle));
            ui.heading(format!("{} · {title}", id.set));
            ui.hyperlink_to("puzzle page ↗", core.web_url(&id));
            if ui.button("Fetch").on_hover_text("re-fetch the description and the input").clicked() {
                cx.actions.push(Action::Send(Command::Fetch(id.clone())));
            }
            ui.separator();
            ui.label("Part");
            for p in logic::selectable_parts(snap.visible_parts.max(tab.part), core.parts_per_puzzle()) {
                let label = if solved(p) { format!("{p} ✔") } else { p.to_string() };
                if ui.selectable_label(tab.part == p, label).clicked() {
                    tab.part_picked = true;
                    tab.set_part(p);
                }
            }
            ui.separator();
            // Solution picker for the current part.
            let options: Vec<(SolutionId, String)> = tree_p
                .and_then(|t| t.parts.iter().find(|x| x.part.part == tab.part))
                .map(|x| x.solutions.iter().map(|s| (s.id.clone(), s.name.clone())).collect())
                .unwrap_or_default();
            let current = selected_sol
                .as_ref()
                .map(|s| options.iter().find(|(i, _)| i == s).map(|(_, n)| n.clone()).unwrap_or_else(|| s.0.clone()))
                .unwrap_or_else(|| "(no solution)".into());
            egui::ComboBox::from_id_salt(("tab-solution", id.set, id.puzzle)).selected_text(current).show_ui(
                ui,
                |ui| {
                    for (sid, name) in &options {
                        if ui.selectable_label(selected_sol.as_ref() == Some(sid), name).on_hover_text(&sid.0).clicked()
                        {
                            cx.actions.push(Action::Send(Command::PickSolution {
                                part: part_ref.clone(),
                                solution: sid.clone(),
                            }));
                        }
                    }
                    if ui.button("New solution…").clicked() {
                        cx.actions.push(Action::Scaffold { id: id.clone(), part: Some(tab.part) });
                    }
                },
            );
            ui.separator();
            ui.toggle_value(&mut tab.show_desc, "Description");
            ui.toggle_value(&mut tab.show_log, "Log");
        });
        if let Some(e) = &snap.last_error {
            ui.colored_label(ui.visuals().error_fg_color, e);
        }
        if let Some(a) = &snap.accepted {
            ui.label(
                RichText::new(format!("Accepted answer for part {}: {a}", tab.part)).color(tone_color(ui, Tone::Good)),
            );
        }
    });

    // ---------------------------------------------------------------- description
    if tab.show_desc {
        egui::Panel::left(("tab-desc", id.set, id.puzzle)).resizable(true).default_size(420.0).min_size(160.0).show(
            ui,
            |ui| {
                egui::ScrollArea::vertical()
                    .id_salt(("desc-scroll", id.set, id.puzzle))
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let drawn = core.with_session(&id, |s| match &s.description {
                            Some(d) => {
                                for p in &d.parts {
                                    crate::doc::doc_ui(ui, &p.doc);
                                    if let Some(a) = &p.answer {
                                        ui.label(
                                            RichText::new(format!("Your puzzle answer was {a}."))
                                                .color(tone_color(ui, Tone::Good)),
                                        );
                                    }
                                    ui.separator();
                                }
                                true
                            }
                            None => false,
                        });
                        if drawn != Some(true) {
                            ui.weak("No description yet (locked, offline, not logged in, or still loading).");
                        }
                    });
            },
        );
    }

    // ---------------------------------------------------------------- log
    if tab.show_log {
        egui::Panel::bottom(("tab-log", id.set, id.puzzle)).resizable(true).default_size(150.0).min_size(60.0).show(
            ui,
            |ui| {
                log_ui(ui, tab, core, &part_ref, shown.as_ref(), &snap.indices);
            },
        );
    }

    // ---------------------------------------------------------------- central
    egui::CentralPanel::default().show(ui, |ui| {
        samples_ui(ui, tab, &snap, selected_sol.as_ref(), cx);
        ui.separator();
        output_ui(ui, tab, &snap, shown.as_ref(), &submit, cx);
    });
}

fn samples_ui(ui: &mut Ui, tab: &mut TabState, snap: &Snap, sol: Option<&SolutionId>, cx: &mut TabCtx<'_>) {
    let part = tab.id.part(tab.part);
    egui::CollapsingHeader::new(format!("Samples ({})", snap.samples.len()))
        .id_salt(("samples", tab.id.set, tab.id.puzzle))
        .default_open(true)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                if ui.button("▶ Run samples").clicked() {
                    cx.actions.push(Action::Send(Command::RunSample {
                        part: part.clone(),
                        solution: None,
                        sample: None,
                    }));
                    tab.run_auto = true;
                }
                if ui.button("Add").clicked() {
                    tab.editor = Some(SampleEditor::default());
                }
            });
            egui::ScrollArea::vertical().id_salt(("samples-list", tab.id.set, tab.id.puzzle)).max_height(110.0).show(
                ui,
                |ui| {
                    if snap.samples.is_empty() {
                        ui.weak("No samples. Add one, or fetch the description.");
                    }
                    for (n, (s, full)) in snap.samples.iter().enumerate() {
                        let i = s.index;
                        ui.horizontal(|ui| {
                            let editing = tab.editor.as_ref().is_some_and(|e| e.index == Some(i));
                            let first = s.input.lines().next().unwrap_or("").chars().take(24).collect::<String>();
                            let label = format!(
                                "#{}  expected {}  ({first}…){}",
                                n + 1,
                                s.expected.as_deref().unwrap_or("?"),
                                if s.source == SampleSource::Extracted { "" } else { "  [user]" }
                            );
                            if ui.selectable_label(editing, label).clicked() {
                                tab.editor =
                                    if editing { None } else { Some(SampleEditor::from_sample(i, full, tab.part)) };
                            }
                            let rec = sol.and_then(|sol| {
                                snap.runs
                                    .iter()
                                    .find(|r| &r.key.solution == sol && r.key.input == InputKindKey::Sample(i))
                            });
                            if let Some(r) = rec {
                                badge_ui(ui, &logic::run_badge(r));
                                if let Some(a) = r.answer() {
                                    ui.monospace(a);
                                }
                            }
                            if ui.small_button("▶").on_hover_text("run this sample").clicked() {
                                cx.actions.push(Action::Send(Command::RunSample {
                                    part: part.clone(),
                                    solution: None,
                                    sample: Some(i),
                                }));
                                tab.run_auto = false;
                                tab.run_sel =
                                    sol.map(|s| RunKey { solution: s.clone(), input: InputKindKey::Sample(i) });
                            }
                        });
                    }
                },
            );
            let mut close = false;
            if let Some(ed) = &mut tab.editor {
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    ui.label(match ed.index.and_then(|i| snap.samples.iter().position(|(s, _)| s.index == i)) {
                        Some(n) => format!("Edit sample #{}", n + 1),
                        None => "New sample".into(),
                    });
                    ui.add(
                        egui::TextEdit::multiline(&mut ed.input)
                            .font(egui::TextStyle::Monospace)
                            .desired_rows(4)
                            .desired_width(f32::INFINITY)
                            .hint_text("sample input"),
                    );
                    ui.horizontal(|ui| {
                        ui.label("Expected");
                        ui.add(egui::TextEdit::singleline(&mut ed.expected).desired_width(160.0).hint_text("answer"));
                        if ui.button("Save").clicked() {
                            cx.actions.push(Action::Send(Command::SetSample {
                                puzzle: part.puzzle.clone(),
                                index: ed.index,
                                sample: ed.sample(part.part),
                            }));
                            close = true;
                        }
                        if let Some(i) = ed.index
                            && ui.button("Remove").clicked()
                        {
                            cx.actions.push(Action::Send(Command::RemoveSample { part: part.clone(), index: i }));
                            close = true;
                        }
                        if ui.button("Cancel").clicked() {
                            close = true;
                        }
                    });
                });
            }
            if close {
                tab.editor = None;
            }
        });
}

fn run_label(k: &RunKey, indices: &[usize]) -> String {
    format!("{} · {}", logic::short_solution(&k.solution.0), logic::input_label(&k.input, indices))
}

fn output_ui(
    ui: &mut Ui,
    tab: &mut TabState,
    snap: &Snap,
    shown: Option<&RunSummary>,
    submit: &SubmitState,
    cx: &mut TabCtx<'_>,
) {
    let core = cx.core;
    let part = tab.id.part(tab.part);
    // Run selector + actions.
    ui.horizontal_wrapped(|ui| {
        ui.label("Run");
        let text = tab.run_sel.as_ref().map(|k| run_label(k, &snap.indices)).unwrap_or_else(|| "(none yet)".into());
        egui::ComboBox::from_id_salt(("run-sel", tab.id.set, tab.id.puzzle)).selected_text(text).show_ui(ui, |ui| {
            if ui.selectable_label(tab.run_auto, "latest (auto)").clicked() {
                tab.run_auto = true;
            }
            for r in &snap.runs {
                if ui
                    .selectable_label(
                        !tab.run_auto && tab.run_sel.as_ref() == Some(&r.key),
                        run_label(&r.key, &snap.indices),
                    )
                    .clicked()
                {
                    tab.run_auto = false;
                    tab.run_sel = Some(r.key.clone());
                }
            }
        });
        ui.separator();
        if ui.button("Run real input").on_hover_text("fetches the input if needed").clicked() {
            cx.actions.push(Action::Send(Command::RunReal { part: part.clone(), solution: None }));
            tab.run_auto = true;
        }
        let enabled = matches!(submit, SubmitState::Enabled { .. });
        let btn = ui.add_enabled(enabled, egui::Button::new("Submit…"));
        let btn = match submit {
            SubmitState::Disabled { reason } => btn.on_disabled_hover_text(reason),
            SubmitState::Enabled { answer } => btn.on_hover_text(format!("submit {answer} for part {}", tab.part)),
        };
        if btn.clicked()
            && let SubmitState::Enabled { answer } = submit
        {
            let title = snap.title.clone().unwrap_or_default();
            cx.actions.push(Action::Submit(SubmitDialog {
                part: part.clone(),
                answer: answer.clone(),
                title: format!("{} · Day {}: {title}", tab.id.set, tab.id.puzzle),
            }));
        }
        if snap.runs.iter().any(|r| r.running) && ui.button("Cancel").clicked() {
            cx.actions.push(Action::Send(Command::Cancel { part: part.clone() }));
        }
    });

    // Status line.
    ui.horizontal_wrapped(|ui| match shown {
        None => {
            ui.weak("No run yet. Pick a solution and run the samples.");
        }
        Some(r) => {
            if r.running {
                ui.spinner();
            }
            badge_ui(ui, &logic::run_badge(r));
            if let Some(o) = &r.outcome {
                ui.weak(logic::format_duration(o.duration));
            }
            match r.answer() {
                Some(a) => {
                    ui.label("answer");
                    ui.monospace(RichText::new(a).strong());
                }
                None if !r.running => {
                    ui.weak("no answer");
                }
                None => {}
            }
            if let Some(adv_core::verdict::Verdict::Fail { expected }) = &r.verdict {
                ui.weak(format!("(expected {expected})"));
            }
        }
    });

    // Scene + timeline.
    let Some(r) = shown else { return };
    let key = r.key.clone();
    tab.playback.track_run(Some((key.clone(), r.started_at)));
    let (len, label) = core
        .with_session(&tab.id, |s| {
            s.run(tab.part, &key).map(|rec| {
                let len = rec.timeline.len();
                let cur = if tab.playback.follow { len.saturating_sub(1) } else { tab.playback.current };
                (len, rec.timeline.frame_label(cur).map(str::to_string))
            })
        })
        .flatten()
        .unwrap_or((0, None));
    tab.playback.before_bar(len);
    let dt = ui.input(|i| i.stable_dt).min(0.25);
    if tab.playback.advance(len, dt) {
        ui.ctx().request_repaint_after(std::time::Duration::from_secs_f32(1.0 / tab.playback.fps.max(0.1)));
    }
    let bar_h = 30.0;
    let avail = ui.available_size();
    let scene_h = (avail.y - bar_h).max(80.0);
    let frame = match tab.playback.pick(len) {
        FramePick::Live => None,
        FramePick::Frame(i) => Some(i),
    };
    let salt = format!("{}/{}/{}", tab.id.event, tab.id.set, tab.id.puzzle);
    let real_verbosity = core.project().config.real_verbosity;
    let is_real = key.input == InputKindKey::Real;
    ui.allocate_ui(egui::vec2(avail.x, scene_h), |ui| {
        ui.set_min_size(egui::vec2(avail.x, scene_h));
        let mut draw = |scene: &adv_viz::Scene| {
            // Views are only emitted at verbosity >= 2; real input defaults to 1 for speed.
            if is_real && scene.views.is_empty() && real_verbosity < 2 {
                ui.weak(format!(
                    "No views: real input runs at verbosity {real_verbosity}, and views need 2 or more. \
                     Set `real_verbosity = 2` in .adv/config.toml to visualize real runs."
                ));
                return;
            }
            for vid in scene.views.keys() {
                tab.ctxs
                    .entry(vid.clone())
                    .or_insert_with(|| EguiCtx { id_salt: format!("{salt}/{vid}"), ..Default::default() });
            }
            cx.registry.scene_ui(scene, ui, &mut tab.ctxs);
        };
        // A thinned-away frame falls back to the live scene.
        let drawn = core.with_scene(&part, &key, frame, &mut draw).is_some();
        if !drawn && frame.is_some() {
            core.with_scene(&part, &key, None, &mut draw);
        }
    });
    ui.horizontal(|ui| {
        let before = tab.playback.current;
        let was_playing = tab.playback.playing;
        let resp = ui
            .scope(|ui| {
                ui.set_max_width((ui.available_width() - 110.0).max(120.0));
                timeline_ui(ui, len, &mut tab.playback.current, &mut tab.playback.playing, |_| label.clone())
            })
            .inner;
        // `timeline_ui` steps once per call while playing; we drive playback by fps instead.
        if was_playing && !resp.play_toggled {
            if tab.playback.playing {
                tab.playback.current = tab.playback.current.saturating_sub(1);
            } else {
                tab.playback.playing = true;
            }
        }
        let user_changed = tab.playback.current != before;
        tab.playback.after_bar(len, user_changed, resp.play_toggled);
        ui.add(egui::DragValue::new(&mut tab.playback.fps).range(1.0..=240.0).suffix(" fps").speed(1.0));
        if tab.playback.follow {
            ui.weak("live");
        }
    });
}

fn line_color(ui: &Ui, kind: LineKind) -> egui::Color32 {
    let v = ui.visuals();
    match kind {
        LineKind::Build | LineKind::Trace => v.weak_text_color(),
        LineKind::Stdout => v.text_color(),
        LineKind::Info => tone_color(ui, Tone::Busy),
        LineKind::Stderr | LineKind::Warn => v.warn_fg_color,
        LineKind::Error => v.error_fg_color,
    }
}

fn log_ui(
    ui: &mut Ui,
    tab: &TabState,
    core: &AppCore,
    part: &adv_core::PartRef,
    shown: Option<&RunSummary>,
    indices: &[usize],
) {
    let Some(r) = shown else {
        ui.weak("Log: no run selected.");
        return;
    };
    ui.label(RichText::new(format!("Log · {}", run_label(&r.key, indices))).strong());
    let row_h = ui.text_style_height(&egui::TextStyle::Monospace);
    core.with_session(&tab.id, |s| {
        let Some(rec) = s.run(part.part, &r.key) else { return };
        let total = rec.build_log.len() + rec.log.len();
        if total == 0 {
            ui.weak("(empty)");
            return;
        }
        egui::ScrollArea::both()
            .id_salt(("log-scroll", tab.id.set, tab.id.puzzle))
            .auto_shrink([false, false])
            .stick_to_bottom(true)
            .show_rows(ui, row_h, total, |ui, range| {
                for i in range {
                    if let Some((prefix, text, kind)) = logic::log_row(&rec.build_log, &rec.log, i) {
                        let color = line_color(ui, kind);
                        ui.add(
                            egui::Label::new(RichText::new(format!("{prefix}{text}")).monospace().color(color))
                                .wrap_mode(egui::TextWrapMode::Extend),
                        );
                    }
                }
            });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn editor_sample() {
        let s = Sample::new("1\n2\n", SampleSource::Extracted).with(1, "3").with(2, "9");
        let mut e = SampleEditor::from_sample(2, &s, 1);
        assert_eq!(e.index, Some(2));
        assert_eq!(e.expected, "3");
        assert_eq!(e.sample(1), Sample { source: SampleSource::User, ..s.clone() });
        e.expected = "  ".into();
        assert_eq!(e.sample(1).expected_for(1), None);
        assert!(e.sample(1).applies(1), "blank = unknown answer, still a part 1 sample");
        assert_eq!(e.sample(1).expected_for(2), Some("9"), "other parts are kept");
        // A new sample applies to the current part only.
        let n = SampleEditor { input: "x".into(), expected: "5".into(), ..Default::default() };
        assert_eq!(n.sample(2).expected.keys().copied().collect::<Vec<_>>(), vec![2]);
    }

    #[test]
    fn titles() {
        let tree = TreeModel::default();
        assert_eq!(tab_title(&tree, &PuzzleId::aoc(2025, 4)), "2025 · day 4");
    }
}
