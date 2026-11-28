//! The samples list of a puzzle tab: inline row editing, keyboard navigation over the text
//! fields only, a ghost row for quick entry, and the ✎ editor.
//!
//! A **row** is `#n │ input │ expected │ ✎ │ ▶ │ badge + answer │ 🗑` for the tab's current
//! part. The input is a single-line text field; a multiline input shows its first line plus
//! `(+N lines)` read-only, and clicking it opens the ✎ editor. The expected field edits this
//! part's answer only (the other parts' answers are kept).
//!
//! **Keys** (only while one of the row fields has focus):
//! - Tab / Shift+Tab move input → expected → next row's input (and back). The buttons never take a
//!   Tab stop: they are not focusable ([`Sense::CLICK`]), and Tab is consumed before egui's own
//!   focus navigation sees it. Past the last field, Tab leaves the list as usual.
//! - Enter commits and moves on like Tab. Enter in the last row's expected lands on the ghost row
//!   (an empty row at the bottom), and Enter in the ghost row's expected adds that sample and
//!   returns to the ghost row's input, so many samples are typed as `input Tab answer Enter …`.
//! - Escape reverts the field (in the ghost row: discards it).
//!
//! **Commits** happen on Enter or when a field loses focus, never per keystroke; the ghost row is
//! added when focus leaves the row. Edit buffers follow the stored sample: when it changes
//! underneath (an engine update, a removal shifting indices), an unfocused field shows the new
//! value. Nothing here runs anything.
//!
//! The **✎ editor** ([`SampleEditor`], [`editor_ui`]) has the multiline input and one checkbox
//! plus answer field per part; parts appear only there, never in the rows.

use crate::badge_ui;
use crate::logic::Badge;
use adv_core::samples::{Sample, SampleSource};
use egui::{Id, Key, Modifiers, RichText, Sense, Ui};
use std::collections::BTreeMap;

// ---------------------------------------------------------------- pure state

/// A row of the list: a sample (by merged index) or the ghost row at the bottom.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum RowKey {
    Sample(usize),
    Ghost,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Field {
    Input,
    Expected,
}

/// One text field of the list.
pub type Slot = (RowKey, Field);

/// Edit buffer of one text field: what the field shows (`text`) and the stored value it was last
/// synced with (`base`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FieldBuf {
    pub base: String,
    pub text: String,
}

impl FieldBuf {
    pub fn new(v: &str) -> Self {
        Self { base: v.into(), text: v.into() }
    }

    /// The stored value is now `current`: show it, unless the user is typing in this field.
    pub fn sync(&mut self, current: &str, focused: bool) {
        if self.base != current {
            self.base = current.to_string();
            if !focused {
                self.text = current.to_string();
            }
        }
    }

    pub fn revert(&mut self) {
        self.text = self.base.clone();
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RowBuf {
    pub input: FieldBuf,
    pub expected: FieldBuf,
}

impl RowBuf {
    fn field(&mut self, f: Field) -> &mut FieldBuf {
        match f {
            Field::Input => &mut self.input,
            Field::Expected => &mut self.expected,
        }
    }
}

/// The input as one line (trailing line breaks dropped), or `None` if it has several lines.
pub fn single_line(input: &str) -> Option<&str> {
    let t = input.trim_end_matches(['\r', '\n']);
    (!t.contains('\n')).then_some(t)
}

/// A multiline input's first line and the number of further lines.
pub fn preview(input: &str) -> (String, usize) {
    let mut lines = input.trim_end_matches(['\r', '\n']).lines();
    let first = lines.next().unwrap_or("").to_string();
    (first, lines.count())
}

/// One row as the list needs it.
#[derive(Debug, Clone, PartialEq)]
pub struct RowView {
    /// Merged-list index: the `SetSample` / `RemoveSample` / `RunSample` address.
    pub index: usize,
    /// The whole merged sample (all parts).
    pub sample: Sample,
    /// Latest run of the selected solution on this sample.
    pub run: Option<RowRun>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RowRun {
    pub badge: Badge,
    pub answer: Option<String>,
    /// The input was edited after this run.
    pub stale: bool,
}

/// What the row's input field shows (the whole input for a multiline one, which is read-only).
fn row_input(s: &Sample) -> &str {
    single_line(&s.input).unwrap_or(&s.input)
}

fn row_expected(s: &Sample, part: u8) -> &str {
    s.expected.get(&part).map(String::as_str).unwrap_or("")
}

/// Per-tab state of the list: one buffer per row (by merged index) and the ghost row.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RowsState {
    pub rows: BTreeMap<usize, RowBuf>,
    pub ghost: RowBuf,
    ghost_had_focus: bool,
}

impl RowsState {
    /// Bring the buffers in line with `rows` (drop vanished rows, adopt changed values).
    pub fn sync(&mut self, rows: &[RowView], part: u8, focused: Option<Slot>) {
        self.rows.retain(|i, _| rows.iter().any(|r| r.index == *i));
        for r in rows {
            let (input, exp) = (row_input(&r.sample), row_expected(&r.sample, part));
            let b = self
                .rows
                .entry(r.index)
                .or_insert_with(|| RowBuf { input: FieldBuf::new(input), expected: FieldBuf::new(exp) });
            let key = RowKey::Sample(r.index);
            b.input.sync(input, focused == Some((key, Field::Input)));
            b.expected.sync(exp, focused == Some((key, Field::Expected)));
        }
    }
}

fn user_source(s: SampleSource) -> SampleSource {
    if s == SampleSource::Ai { SampleSource::Ai } else { SampleSource::User } // editing a worked-out answer makes it yours
}

/// The sample to store for a row edit (`SetSample` at the row's index), or `None` if nothing
/// changed. Only this part's answer is replaced; the other parts' entries are kept. A multiline
/// input is never changed here, and a blank input is ignored (🗑 removes a sample). A changed
/// single-line input keeps the original's trailing line break.
pub fn row_commit(full: &Sample, part: u8, buf: &RowBuf) -> Option<Sample> {
    let mut input = full.input.clone();
    if let Some(cur) = single_line(&full.input) {
        let typed = buf.input.text.as_str();
        if typed != cur && !typed.trim().is_empty() {
            input = format!("{typed}{}", &full.input[cur.len()..]);
        }
    }
    let answer = buf.expected.text.trim();
    let old = full.expected.get(&part).map(|s| s.trim());
    if input == full.input && old == Some(answer) {
        return None;
    }
    let mut expected = full.expected.clone();
    expected.insert(part, answer.to_string());
    Some(Sample { input, expected, source: user_source(full.source), replaces: None })
}

/// The sample the ghost row adds (current part only), or `None` while its input is blank.
pub fn ghost_sample(buf: &RowBuf, part: u8) -> Option<Sample> {
    let input = buf.input.text.as_str();
    (!input.trim().is_empty()).then(|| Sample::new(input, SampleSource::User).with(part, buf.expected.text.trim()))
}

/// The text fields in Tab order: per row its input (single-line only) and expected, then the
/// ghost row.
pub fn tab_order(rows: &[RowView]) -> Vec<Slot> {
    let mut v = Vec::with_capacity(rows.len() * 2 + 2);
    for r in rows {
        let k = RowKey::Sample(r.index);
        if single_line(&r.sample.input).is_some() {
            v.push((k, Field::Input));
        }
        v.push((k, Field::Expected));
    }
    v.push((RowKey::Ghost, Field::Input));
    v.push((RowKey::Ghost, Field::Expected));
    v
}

/// The field Tab (or Shift+Tab with `back`) moves to from `cur`; `None` = leave the list.
pub fn step(order: &[Slot], cur: Slot, back: bool) -> Option<Slot> {
    let p = order.iter().position(|s| *s == cur)?;
    if back { p.checked_sub(1).map(|q| order[q]) } else { order.get(p + 1).copied() }
}

/// The field Enter moves to from `cur`: like Tab, except that the ghost row's expected (which
/// just added its sample) goes back to the ghost row's input.
pub fn enter_target(order: &[Slot], cur: Slot) -> Option<Slot> {
    if cur == (RowKey::Ghost, Field::Expected) { Some((RowKey::Ghost, Field::Input)) } else { step(order, cur, false) }
}

// ---------------------------------------------------------------- editor

/// The ✎ editor: the whole sample, with one checkbox and answer per part.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SampleEditor {
    /// Merged-list index; `None` = a new sample (Save adds it).
    pub index: Option<usize>,
    pub input: String,
    /// Part → (applies, answer), for every part the editor offers.
    pub parts: BTreeMap<u8, (bool, String)>,
    /// The sample as opened (`None` for a new one).
    pub base: Option<Sample>,
}

/// The parts the editor offers: `1..=n` with `n` = the parts in the description, at least 2,
/// and at least the current part and every part the sample has.
pub fn editor_parts(described: usize, current: u8, sample: Option<&Sample>) -> Vec<u8> {
    let most = sample.and_then(|s| s.expected.keys().max().copied()).unwrap_or(0);
    let n = u8::try_from(described).unwrap_or(u8::MAX).max(2).max(current).max(most);
    (1..=n).collect()
}

impl SampleEditor {
    /// A new sample applying to `part`.
    pub fn new(part: u8, parts: &[u8]) -> Self {
        Self { parts: parts.iter().map(|p| (*p, (*p == part, String::new()))).collect(), ..Default::default() }
    }

    pub fn from_sample(index: usize, s: &Sample, parts: &[u8]) -> Self {
        let mut map: BTreeMap<u8, (bool, String)> = parts.iter().map(|p| (*p, (false, String::new()))).collect();
        for (p, e) in &s.expected {
            map.insert(*p, (true, e.clone()));
        }
        Self { index: Some(index), input: s.input.clone(), parts: map, base: Some(s.clone()) }
    }

    /// The sample to store with `SetSample`, or `None` if no part is checked.
    pub fn sample(&self) -> Option<Sample> {
        let expected: BTreeMap<u8, String> =
            self.parts.iter().filter(|(_, (on, _))| *on).map(|(p, (_, e))| (*p, e.trim().to_string())).collect();
        if expected.is_empty() {
            return None;
        }
        let source = user_source(self.base.as_ref().map_or(SampleSource::User, |b| b.source));
        Some(Sample { input: self.input.clone(), expected, source, replaces: None })
    }

    /// Whether the user changed anything since it was opened.
    pub fn modified(&self) -> bool {
        let parts: Vec<u8> = self.parts.keys().copied().collect();
        match (&self.base, self.index) {
            (Some(b), Some(i)) => *self != Self::from_sample(i, b, &parts),
            _ => true,
        }
    }

    /// Keep an open editor in step with the stored sample at its index (`current`; `None` = it
    /// is gone). Returns `false` if the editor should close. An unmodified editor reloads a
    /// changed sample; a modified one keeps the user's text.
    pub fn follow(&mut self, current: Option<&Sample>, parts: &[u8]) -> bool {
        let Some(i) = self.index else { return true };
        let Some(cur) = current else { return false };
        if self.base.as_ref() != Some(cur) && !self.modified() {
            *self = Self::from_sample(i, cur, parts);
        }
        true
    }
}

/// What the ✎ editor's buttons asked for.
#[derive(Debug, Clone, PartialEq)]
pub enum EditorEvent {
    Save { index: Option<usize>, sample: Sample },
    Remove(usize),
    Cancel,
}

/// Draw the ✎ editor (`part` = the tab's part, for Remove).
pub fn editor_ui(ui: &mut Ui, ed: &mut SampleEditor, title: &str, part: u8) -> Option<EditorEvent> {
    let mut ev = None;
    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.label(RichText::new(title).strong());
        ui.add(
            egui::TextEdit::multiline(&mut ed.input)
                .font(egui::TextStyle::Monospace)
                .desired_rows(4)
                .desired_width(f32::INFINITY)
                .hint_text("sample input"),
        );
        for (p, (on, answer)) in ed.parts.iter_mut() {
            ui.horizontal(|ui| {
                ui.checkbox(on, format!("Part {p}"));
                ui.add_enabled(
                    *on,
                    egui::TextEdit::singleline(answer).desired_width(160.0).hint_text("answer (blank = unknown)"),
                );
            });
        }
        ui.horizontal(|ui| {
            let sample = ed.sample();
            let save = ui.add_enabled(sample.is_some(), egui::Button::new("Save"));
            if let Some(s) = sample
                && save.on_disabled_hover_text("check at least one part").clicked()
            {
                ev = Some(EditorEvent::Save { index: ed.index, sample: s });
            }
            if let Some(i) = ed.index
                && ui.button(format!("Remove from part {part}")).clicked()
            {
                ev = Some(EditorEvent::Remove(i));
            }
            if ui.button("Cancel").clicked() {
                ev = Some(EditorEvent::Cancel);
            }
        });
    });
    ev
}

// ---------------------------------------------------------------- the list

/// What the user did in the list.
#[derive(Debug, Clone, PartialEq)]
pub enum RowEvent {
    /// `SetSample { index: Some(index), sample }`.
    Commit {
        index: usize,
        sample: Sample,
    },
    /// `SetSample { index: None, sample }` (from the ghost row).
    Add(Sample),
    Run(usize),
    /// Toggle the ✎ editor of this row.
    Edit(usize),
    /// `RemoveSample` from the current part.
    Remove(usize),
}

/// The egui id of a field (stable per tab salt, row and field).
pub fn field_id(salt: Id, slot: Slot) -> Id {
    salt.with(slot)
}

fn focus(ui: &Ui, id: Id) {
    ui.memory_mut(|m| {
        m.request_focus(id);
        m.move_focus(egui::FocusDirection::None);
    });
}

/// A small button that never takes keyboard focus (no Tab stop).
fn quiet_button(ui: &mut Ui, text: &str, hint: &str) -> bool {
    ui.add(egui::Button::new(text).small().sense(Sense::CLICK)).on_hover_text(hint).clicked()
}

const EXPECTED_W: f32 = 110.0;

/// Draw the rows and the ghost row. `below(ui, index)` is called after each sample row (the ✎
/// editor expands there).
pub fn rows_ui(
    ui: &mut Ui,
    st: &mut RowsState,
    salt: Id,
    part: u8,
    rows: &[RowView],
    below: &mut dyn FnMut(&mut Ui, usize),
) -> Vec<RowEvent> {
    let mut out = Vec::new();
    let order = tab_order(rows);
    let focused_id = ui.memory(|m| m.focused());
    let cur = order.iter().copied().find(|s| Some(field_id(salt, *s)) == focused_id);
    st.sync(rows, part, cur);

    // Tab / Shift+Tab between our fields only (before the text fields see the key).
    if let Some(c) = cur {
        // The key event's own modifiers (as egui's focus navigation reads them).
        let tab = ui.input(|i| {
            i.events.iter().find_map(|e| match e {
                egui::Event::Key { key: Key::Tab, pressed: true, modifiers, .. } => Some(modifiers.shift),
                _ => None,
            })
        });
        if let Some(shift) = tab
            && let Some(t) = step(&order, c, shift)
        {
            ui.input_mut(|i| i.consume_key(if shift { Modifiers::SHIFT } else { Modifiers::NONE }, Key::Tab));
            focus(ui, field_id(salt, t));
        }
    }

    let input_w = (ui.available_width() - 330.0).clamp(100.0, 520.0);
    let row_h = ui.spacing().interact_size.y;
    // After a field's response: commit / revert on focus loss, Enter moves on.
    let finish = |ui: &mut Ui, resp: &egui::Response, slot: Slot, buf: &mut RowBuf, full: &Sample| {
        if !resp.lost_focus() {
            return None;
        }
        let (esc, enter) = ui.input(|i| (i.key_pressed(Key::Escape), i.key_pressed(Key::Enter)));
        if esc {
            buf.field(slot.1).revert();
            return None;
        }
        if enter && let Some(t) = enter_target(&order, slot) {
            ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter));
            focus(ui, field_id(salt, t));
        }
        row_commit(full, part, buf)
    };

    for (n, r) in rows.iter().enumerate() {
        let key = RowKey::Sample(r.index);
        let buf = st.rows.get_mut(&r.index).expect("synced");
        ui.horizontal(|ui| {
            if r.sample.source == SampleSource::AiDerived {
                ui.add_sized([26.0, row_h], egui::Label::new(RichText::new(format!("#{}≈", n + 1)).weak()))
                    .on_hover_text(
                        "found by Find samples, with an answer it worked out from the rules (the puzzle text \
                         does not state it): worth checking. Editing the answer makes it yours.",
                    );
            } else {
                ui.add_sized([26.0, row_h], egui::Label::new(RichText::new(format!("#{}", n + 1)).weak()));
            }
            if single_line(&r.sample.input).is_some() {
                let resp = ui.add(
                    egui::TextEdit::singleline(&mut buf.input.text)
                        .id(field_id(salt, (key, Field::Input)))
                        .font(egui::TextStyle::Monospace)
                        .desired_width(input_w)
                        .hint_text("input"),
                );
                if let Some(s) = finish(ui, &resp, (key, Field::Input), buf, &r.sample) {
                    out.push(RowEvent::Commit { index: r.index, sample: s });
                }
            } else {
                let (first, more) = preview(&r.sample.input);
                let text = RichText::new(format!("{first}  (+{more} lines)")).monospace();
                let resp = ui
                    .add_sized([input_w, row_h], egui::Label::new(text).truncate().sense(Sense::CLICK))
                    .on_hover_text("multiline input: click to edit")
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                if resp.clicked() {
                    out.push(RowEvent::Edit(r.index));
                }
            }
            let resp = ui.add(
                egui::TextEdit::singleline(&mut buf.expected.text)
                    .id(field_id(salt, (key, Field::Expected)))
                    .desired_width(EXPECTED_W)
                    .hint_text("answer"),
            );
            if let Some(s) = finish(ui, &resp, (key, Field::Expected), buf, &r.sample) {
                out.push(RowEvent::Commit { index: r.index, sample: s });
            }
            if quiet_button(ui, "✎", "edit: multiline input and parts") {
                out.push(RowEvent::Edit(r.index));
            }
            if quiet_button(ui, "▶", "run this sample") {
                out.push(RowEvent::Run(r.index));
            }
            if let Some(run) = &r.run {
                ui.scope(|ui| {
                    if run.stale {
                        ui.multiply_opacity(0.45);
                    }
                    badge_ui(ui, &run.badge);
                    if let Some(a) = &run.answer {
                        ui.monospace(a);
                    }
                    if run.stale {
                        ui.weak("edited – not re-run");
                    }
                });
            }
            if quiet_button(ui, "🗑", &format!("remove from part {part} (Reset brings fetched samples back)")) {
                out.push(RowEvent::Remove(r.index));
            }
        });
        below(ui, r.index);
    }

    // Ghost row: typing here adds a sample once focus leaves the row (or on Enter in its answer).
    let ghost_ids = [field_id(salt, (RowKey::Ghost, Field::Input)), field_id(salt, (RowKey::Ghost, Field::Expected))];
    let mut discard = false;
    ui.horizontal(|ui| {
        ui.add_sized([26.0, row_h], egui::Label::new(RichText::new("+").weak()));
        let resp = ui.add(
            egui::TextEdit::singleline(&mut st.ghost.input.text)
                .id(ghost_ids[0])
                .font(egui::TextStyle::Monospace)
                .desired_width(input_w)
                .hint_text("new sample input"),
        );
        let (esc, enter) = ui.input(|i| (i.key_pressed(Key::Escape), i.key_pressed(Key::Enter)));
        if resp.lost_focus() {
            discard |= esc;
            if enter && !esc {
                ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter));
                focus(ui, ghost_ids[1]);
            }
        }
        let resp = ui.add(
            egui::TextEdit::singleline(&mut st.ghost.expected.text)
                .id(ghost_ids[1])
                .desired_width(EXPECTED_W)
                .hint_text("answer"),
        );
        let (esc, enter) = ui.input(|i| (i.key_pressed(Key::Escape), i.key_pressed(Key::Enter)));
        if resp.lost_focus() {
            discard |= esc;
            if enter && !esc {
                ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter));
                if let Some(s) = ghost_sample(&st.ghost, part) {
                    out.push(RowEvent::Add(s));
                    st.ghost = RowBuf::default();
                }
                focus(ui, ghost_ids[0]);
            }
        }
    });
    let now = ui.memory(|m| m.focused()).is_some_and(|f| ghost_ids.contains(&f));
    if discard {
        st.ghost = RowBuf::default();
    } else if st.ghost_had_focus
        && !now
        && let Some(s) = ghost_sample(&st.ghost, part)
    {
        out.push(RowEvent::Add(s));
        st.ghost = RowBuf::default();
    }
    st.ghost_had_focus = now;
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logic::Tone;
    use egui::{Context, Event, Pos2, RawInput, Rect, vec2};

    fn row(index: usize, input: &str, part: u8, exp: &str) -> RowView {
        RowView { index, sample: Sample::new(input, SampleSource::Extracted).with(part, exp), run: None }
    }

    #[test]
    fn lines_and_preview() {
        assert_eq!(single_line("2x3x4"), Some("2x3x4"));
        assert_eq!(single_line("2x3x4\n"), Some("2x3x4"));
        assert_eq!(single_line("1\n2\n"), None);
        assert_eq!(preview("1\n2\n3\n"), ("1".into(), 2));
        assert_eq!(preview("abc"), ("abc".into(), 0));
    }

    #[test]
    fn field_buffers_follow_the_stored_value() {
        let mut b = FieldBuf::new("a");
        b.text = "typed".into();
        b.sync("a", false);
        assert_eq!(b.text, "typed", "unchanged value keeps the edit");
        b.sync("b", true);
        assert_eq!((b.base.as_str(), b.text.as_str()), ("b", "typed"), "focused field keeps typing");
        b.sync("c", false);
        assert_eq!(b.text, "c", "changed underneath: reset");
        b.text = "x".into();
        b.revert();
        assert_eq!(b.text, "c");
    }

    #[test]
    fn rows_state_sync() {
        let mut st = RowsState::default();
        let rows = vec![row(0, "a\n", 1, "1"), row(3, "x\ny\n", 1, "")];
        st.sync(&rows, 1, None);
        assert_eq!(st.rows[&0].input.text, "a", "single-line input without its line break");
        assert_eq!(st.rows[&3].input.text, "x\ny\n");
        st.rows.get_mut(&0).unwrap().expected.text = "9".into();
        // Row 3 vanished; row 0 now holds another sample: both fields reset.
        st.sync(&[row(0, "b", 1, "2")], 1, None);
        assert_eq!(st.rows.keys().copied().collect::<Vec<_>>(), vec![0]);
        assert_eq!((st.rows[&0].input.text.as_str(), st.rows[&0].expected.text.as_str()), ("b", "2"));
    }

    #[test]
    fn commits_keep_other_parts() {
        let full = Sample::new("2x3x4\n", SampleSource::Extracted).with(1, "58").with(2, "34");
        let mut buf = RowBuf { input: FieldBuf::new("2x3x4"), expected: FieldBuf::new("34") };
        assert_eq!(row_commit(&full, 2, &buf), None, "nothing changed");
        buf.expected.text = " 34 ".into();
        assert_eq!(row_commit(&full, 2, &buf), None, "whitespace only");
        buf.expected.text = "35".into();
        let s = row_commit(&full, 2, &buf).unwrap();
        assert_eq!(s.expected_for(1), Some("58"), "part 1 kept");
        assert_eq!(s.expected_for(2), Some("35"));
        assert_eq!((s.source, s.input.as_str()), (SampleSource::User, "2x3x4\n"));
        buf.input.text = "1x1x10".into();
        assert_eq!(row_commit(&full, 2, &buf).unwrap().input, "1x1x10\n", "trailing line break kept");
        buf.input.text = "  ".into();
        assert_eq!(row_commit(&full, 2, &buf).unwrap().input, "2x3x4\n", "blank input ignored");
        // Clearing the answer keeps the part (unknown answer).
        let buf = RowBuf { input: FieldBuf::new("2x3x4"), expected: FieldBuf { base: "34".into(), text: "".into() } };
        let s = row_commit(&full, 2, &buf).unwrap();
        assert!(s.applies(2) && s.expected_for(2).is_none());
        // A multiline input is never changed from the row.
        let multi = Sample::new("1\n2\n", SampleSource::User).with(1, "3");
        let buf = RowBuf { input: FieldBuf::new("zzz"), expected: FieldBuf::new("3") };
        assert_eq!(row_commit(&multi, 1, &buf), None);
        // AI samples stay AI.
        let ai = Sample::new("q", SampleSource::Ai).with(1, "");
        let buf = RowBuf { input: FieldBuf::new("q"), expected: FieldBuf::new("7") };
        assert_eq!(row_commit(&ai, 1, &buf).unwrap().source, SampleSource::Ai);
    }

    #[test]
    fn ghost_samples() {
        let mut g = RowBuf::default();
        assert_eq!(ghost_sample(&g, 2), None);
        g.input.text = "(())".into();
        g.expected.text = " 0 ".into();
        let s = ghost_sample(&g, 2).unwrap();
        assert_eq!(s, Sample::new("(())", SampleSource::User).with(2, "0"));
        assert!(!s.applies(1), "current part only");
    }

    #[test]
    fn tab_order_skips_multiline_inputs() {
        use Field::*;
        use RowKey::*;
        let rows = vec![row(0, "a", 1, ""), row(2, "x\ny", 1, ""), row(5, "b", 1, "")];
        let order = tab_order(&rows);
        assert_eq!(
            order,
            vec![
                (Sample(0), Input),
                (Sample(0), Expected),
                (Sample(2), Expected),
                (Sample(5), Input),
                (Sample(5), Expected),
                (Ghost, Input),
                (Ghost, Expected)
            ]
        );
        assert_eq!(step(&order, (Sample(0), Expected), false), Some((Sample(2), Expected)));
        assert_eq!(step(&order, (Sample(5), Input), true), Some((Sample(2), Expected)));
        assert_eq!(step(&order, (Sample(0), Input), true), None, "leaves the list");
        assert_eq!(step(&order, (Ghost, Expected), false), None);
        assert_eq!(enter_target(&order, (Sample(5), Expected)), Some((Ghost, Input)), "last row → ghost");
        assert_eq!(enter_target(&order, (Ghost, Expected)), Some((Ghost, Input)));
        assert_eq!(enter_target(&order, (Ghost, Input)), Some((Ghost, Expected)));
    }

    #[test]
    fn editor_parts_and_samples() {
        assert_eq!(editor_parts(0, 1, None), vec![1, 2], "at least 2");
        assert_eq!(editor_parts(3, 1, None), vec![1, 2, 3]);
        let s = Sample::new("1\n2\n", SampleSource::Extracted).with(1, "3").with(4, "9");
        assert_eq!(editor_parts(2, 1, Some(&s)), vec![1, 2, 3, 4]);

        let mut e = SampleEditor::from_sample(2, &s, &[1, 2]);
        assert_eq!(e.index, Some(2));
        assert_eq!(e.parts[&1], (true, "3".into()));
        assert_eq!(e.parts[&2], (false, String::new()));
        assert!(!e.modified());
        assert_eq!(e.sample(), Some(Sample { source: SampleSource::User, ..s.clone() }));
        e.parts.get_mut(&2).unwrap().0 = true;
        e.parts.get_mut(&1).unwrap().1 = "  ".into();
        assert!(e.modified());
        let out = e.sample().unwrap();
        assert!(out.applies(1) && out.expected_for(1).is_none(), "blank = unknown answer");
        assert!(out.applies(2) && out.expected_for(4) == Some("9"));
        for on in e.parts.values_mut() {
            on.0 = false;
        }
        assert_eq!(e.sample(), None, "no part checked: nothing to save");

        // "+ Add": the current part is checked, the other parts visible.
        let n = SampleEditor::new(2, &[1, 2]);
        assert!(n.parts[&2].0);
        assert!(!n.parts[&1].0);
        assert!(n.sample().is_some_and(|s| s.expected.keys().copied().collect::<Vec<_>>() == vec![2]));
    }

    #[test]
    fn editor_follows_the_stored_sample() {
        let s = Sample::new("a", SampleSource::Extracted).with(1, "1");
        let mut e = SampleEditor::from_sample(0, &s, &[1, 2]);
        let changed = s.clone().with(1, "2");
        assert!(e.follow(Some(&changed), &[1, 2]));
        assert_eq!(e.parts[&1].1, "2", "unmodified editor reloads");
        e.input = "mine".into();
        assert!(e.follow(Some(&s), &[1, 2]));
        assert_eq!(e.input, "mine", "modified editor keeps the user's text");
        assert!(!e.follow(None, &[1, 2]), "sample gone: close");
        assert!(SampleEditor::new(1, &[1, 2]).follow(None, &[1, 2]), "a new sample's editor stays");
    }

    // ------------------------------------------------------------ headless egui

    struct Harness {
        ctx: Context,
        st: RowsState,
        rows: Vec<RowView>,
        salt: Id,
    }

    fn key(key: Key, modifiers: Modifiers) -> Event {
        Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers }
    }

    impl Harness {
        fn new(rows: Vec<RowView>) -> Self {
            let mut h = Self { ctx: Context::default(), st: RowsState::default(), rows, salt: Id::unique("rows-test") };
            h.frame(vec![]);
            h
        }

        fn frame(&mut self, events: Vec<Event>) -> Vec<RowEvent> {
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 600.0))),
                events,
                ..Default::default()
            };
            let mut out = Vec::new();
            let (st, rows, salt) = (&mut self.st, &self.rows, self.salt);
            let mut full = self.ctx.run_ui(input, |ui| {
                out = rows_ui(ui, st, salt, 1, rows, &mut |_, _| {});
            });
            full.textures_delta.clear();
            out
        }

        fn id(&self, slot: Slot) -> Id {
            field_id(self.salt, slot)
        }

        fn focus(&mut self, slot: Slot) {
            let id = self.id(slot);
            self.ctx.memory_mut(|m| m.request_focus(id));
            self.frame(vec![]);
        }

        fn focused(&self) -> Option<Id> {
            self.ctx.memory(|m| m.focused())
        }
    }

    use Field::{Expected, Input};
    use RowKey::{Ghost, Sample as S};

    #[test]
    fn tab_moves_between_fields_only() {
        let mut h = Harness::new(vec![row(0, "a", 1, "1"), row(4, "b", 1, "2")]);
        h.focus((S(0), Input));
        assert_eq!(h.focused(), Some(h.id((S(0), Input))));
        h.frame(vec![key(Key::Tab, Modifiers::NONE)]);
        assert_eq!(h.focused(), Some(h.id((S(0), Expected))));
        // Not ✎ / ▶ / 🗑: straight to the next row's input.
        h.frame(vec![key(Key::Tab, Modifiers::NONE)]);
        assert_eq!(h.focused(), Some(h.id((S(4), Input))));
        h.frame(vec![key(Key::Tab, Modifiers::SHIFT)]);
        assert_eq!(h.focused(), Some(h.id((S(0), Expected))));
        h.frame(vec![]);
        assert_eq!(h.focused(), Some(h.id((S(0), Expected))), "focus is stable");
    }

    #[test]
    fn row_buttons_take_no_tab_stop() {
        // With nothing focused, Tab focuses the first focusable widget: not the button before it.
        let ctx = Context::default();
        let field = Id::unique("after-button");
        let run = |events: Vec<Event>| {
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(400.0, 200.0))),
                events,
                ..Default::default()
            };
            let mut full = ctx.run_ui(input, |ui| {
                quiet_button(ui, "🗑", "remove");
                let mut s = String::new();
                ui.add(egui::TextEdit::singleline(&mut s).id(field));
            });
            full.textures_delta.clear();
        };
        run(vec![]);
        run(vec![key(Key::Tab, Modifiers::NONE)]);
        run(vec![]);
        assert_eq!(ctx.memory(|m| m.focused()), Some(field));
    }

    #[test]
    fn enter_commits_and_moves_on() {
        let mut h = Harness::new(vec![row(0, "a", 1, ""), row(1, "b", 1, "")]);
        h.focus((S(0), Expected));
        let ev = h.frame(vec![Event::Text("6".into())]);
        assert!(ev.is_empty(), "no commit per keystroke: {ev:?}");
        let ev = h.frame(vec![key(Key::Enter, Modifiers::NONE)]);
        assert_eq!(ev, vec![RowEvent::Commit { index: 0, sample: Sample::new("a", SampleSource::User).with(1, "6") }]);
        h.frame(vec![]);
        assert_eq!(h.focused(), Some(h.id((S(1), Input))));
        // Enter in the last row's expected (unchanged: no commit) lands on the ghost row.
        h.focus((S(1), Expected));
        let ev = h.frame(vec![key(Key::Enter, Modifiers::NONE)]);
        assert!(ev.is_empty(), "{ev:?}");
        h.frame(vec![]);
        assert_eq!(h.focused(), Some(h.id((Ghost, Input))));
    }

    #[test]
    fn tab_commits_the_field_it_leaves() {
        let mut h = Harness::new(vec![row(0, "a", 1, "1")]);
        h.focus((S(0), Input));
        h.frame(vec![Event::Text("b".into())]);
        let ev = h.frame(vec![key(Key::Tab, Modifiers::NONE)]);
        assert_eq!(ev.len(), 1, "{ev:?}");
        let RowEvent::Commit { index: 0, sample } = &ev[0] else { panic!("{ev:?}") };
        assert!(sample.input.ends_with('b') && sample.expected_for(1) == Some("1"), "{sample:?}");
    }

    #[test]
    fn escape_reverts() {
        let mut h = Harness::new(vec![row(0, "a", 1, "1")]);
        h.focus((S(0), Expected));
        h.frame(vec![Event::Text("9".into())]);
        let ev = h.frame(vec![key(Key::Escape, Modifiers::NONE)]);
        assert!(ev.is_empty(), "{ev:?}");
        assert_eq!(h.st.rows[&0].expected.text, "1");
    }

    #[test]
    fn ghost_row_quick_entry() {
        let mut h = Harness::new(vec![]);
        h.focus((Ghost, Input));
        h.frame(vec![Event::Text("(())".into())]);
        assert!(h.frame(vec![key(Key::Tab, Modifiers::NONE)]).is_empty(), "moving within the ghost row adds nothing");
        h.frame(vec![Event::Text("0".into())]);
        let ev = h.frame(vec![key(Key::Enter, Modifiers::NONE)]);
        assert_eq!(ev, vec![RowEvent::Add(Sample::new("(())", SampleSource::User).with(1, "0"))]);
        assert_eq!(h.st.ghost, RowBuf::default());
        h.frame(vec![]);
        assert_eq!(h.focused(), Some(h.id((Ghost, Input))), "ready for the next sample");
        // Leaving the ghost row with only an input adds it with an unknown answer.
        h.frame(vec![Event::Text("()()".into())]);
        let ev = h.frame(vec![key(Key::Escape, Modifiers::NONE)]);
        assert!(ev.is_empty() && h.st.ghost == RowBuf::default(), "Escape discards: {ev:?}");
        h.focus((Ghost, Input));
        h.frame(vec![Event::Text("x".into())]);
        h.ctx.memory_mut(|m| m.request_focus(Id::unique("elsewhere")));
        let ev = h.frame(vec![]);
        assert_eq!(ev, vec![RowEvent::Add(Sample::new("x", SampleSource::User).with(1, ""))]);
    }

    #[test]
    fn stale_runs_are_marked() {
        let mut r = row(0, "a", 1, "1");
        r.run = Some(RowRun {
            badge: crate::logic::Badge { text: "PASS".into(), tone: Tone::Good, hint: None },
            answer: Some("1".into()),
            stale: true,
        });
        let mut h = Harness::new(vec![r]);
        let input =
            RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 600.0))), ..Default::default() };
        let (st, rows, salt) = (&mut h.st, &h.rows, h.salt);
        let mut out = h.ctx.run_ui(input, |ui| {
            rows_ui(ui, st, salt, 1, rows, &mut |_, _| {});
        });
        out.textures_delta.clear();
        let texts = crate::shape_texts(&out.shapes);
        assert!(texts.iter().any(|t| t.contains("edited – not re-run")), "{texts:?}");
        assert!(texts.iter().any(|t| t == "PASS"), "{texts:?}");
    }
}
