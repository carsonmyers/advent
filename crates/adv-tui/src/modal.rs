//! Modal dialogs: their state and their (pure) key handling.

use crate::app::Effect;
use adv_app::Command;
use adv_core::samples::{Sample, SampleSource};
use adv_core::scaffold::{ScaffoldRequest, default_name};
use adv_core::{PartRef, SolutionId};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

/// The open modal (at most one).
#[derive(Debug)]
pub enum Modal {
    Help,
    /// Yes/no question; `on_yes` effects are emitted on `y`/Enter.
    Confirm {
        title: String,
        lines: Vec<String>,
        on_yes: Vec<Effect>,
    },
    /// Pick a solution for a part.
    Picker {
        part: PartRef,
        items: Vec<(SolutionId, String)>,
        cursor: usize,
    },
    Scaffold(ScaffoldForm),
    /// Paste a session token (masked).
    Login {
        instructions: String,
        token: String,
    },
    /// In-app sample editor.
    Sample(SampleForm),
    /// Pick the year (set) the list shows (scrollable, type-to-filter).
    Years(YearPicker),
}

/// What a modal key did.
#[derive(Debug)]
pub enum ModalResult {
    /// Keep the modal open.
    Stay,
    /// Close it, emitting these effects.
    Close(Vec<Effect>),
    /// Close it and show this year in the list (year picker).
    Year(u32),
}

/// A minimal multi-line text area (char-indexed cursor).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextArea {
    pub lines: Vec<String>,
    pub row: usize,
    pub col: usize,
}

impl Default for TextArea {
    fn default() -> Self {
        Self { lines: vec![String::new()], row: 0, col: 0 }
    }
}

fn byte_at(s: &str, col: usize) -> usize {
    s.char_indices().nth(col).map_or(s.len(), |(i, _)| i)
}

impl TextArea {
    pub fn from_text(text: &str) -> Self {
        let text = text.replace("\r\n", "\n");
        let text = text.strip_suffix('\n').unwrap_or(&text);
        let lines: Vec<String> = text.split('\n').map(str::to_string).collect();
        let row = lines.len() - 1;
        let col = lines[row].chars().count();
        Self { lines, row, col }
    }
    /// The text, `\n`-terminated (unless empty).
    pub fn text(&self) -> String {
        let t = self.lines.join("\n");
        if t.is_empty() { t } else { t + "\n" }
    }
    fn line_len(&self, row: usize) -> usize {
        self.lines[row].chars().count()
    }
    /// Apply an editing key; returns false for keys it does not handle.
    pub fn key(&mut self, k: KeyEvent) -> bool {
        match k.code {
            KeyCode::Char(c) if !k.modifiers.contains(KeyModifiers::CONTROL) => {
                let b = byte_at(&self.lines[self.row], self.col);
                self.lines[self.row].insert(b, c);
                self.col += 1;
            }
            KeyCode::Enter => {
                let b = byte_at(&self.lines[self.row], self.col);
                let rest = self.lines[self.row].split_off(b);
                self.lines.insert(self.row + 1, rest);
                self.row += 1;
                self.col = 0;
            }
            KeyCode::Backspace => {
                if self.col > 0 {
                    let b = byte_at(&self.lines[self.row], self.col - 1);
                    self.lines[self.row].remove(b);
                    self.col -= 1;
                } else if self.row > 0 {
                    let line = self.lines.remove(self.row);
                    self.row -= 1;
                    self.col = self.line_len(self.row);
                    self.lines[self.row].push_str(&line);
                }
            }
            KeyCode::Delete => {
                if self.col < self.line_len(self.row) {
                    let b = byte_at(&self.lines[self.row], self.col);
                    self.lines[self.row].remove(b);
                } else if self.row + 1 < self.lines.len() {
                    let next = self.lines.remove(self.row + 1);
                    self.lines[self.row].push_str(&next);
                }
            }
            KeyCode::Left => {
                if self.col > 0 {
                    self.col -= 1;
                } else if self.row > 0 {
                    self.row -= 1;
                    self.col = self.line_len(self.row);
                }
            }
            KeyCode::Right => {
                if self.col < self.line_len(self.row) {
                    self.col += 1;
                } else if self.row + 1 < self.lines.len() {
                    self.row += 1;
                    self.col = 0;
                }
            }
            KeyCode::Up if self.row > 0 => {
                self.row -= 1;
                self.col = self.col.min(self.line_len(self.row));
            }
            KeyCode::Down if self.row + 1 < self.lines.len() => {
                self.row += 1;
                self.col = self.col.min(self.line_len(self.row));
            }
            KeyCode::Home => self.col = 0,
            KeyCode::End => self.col = self.line_len(self.row),
            KeyCode::Up | KeyCode::Down => {}
            _ => return false,
        }
        true
    }
}

/// Single-line field editing (chars + backspace). Returns false for other keys.
/// `"1,2"` / `"1 2"` → `[1, 2]`; empty or non-numeric is an error.
fn parse_parts(s: &str) -> Result<Vec<u8>, String> {
    let parts: Result<Vec<u8>, _> =
        s.split([',', ' ']).filter(|s| !s.is_empty()).map(|s| s.trim().parse::<u8>()).collect();
    let parts = parts.map_err(|_| "parts must be a list like 1,2")?;
    if parts.is_empty() {
        return Err("at least one part is required".into());
    }
    Ok(parts)
}

pub fn edit_line(s: &mut String, k: KeyEvent) -> bool {
    match k.code {
        KeyCode::Char(c) if !k.modifiers.contains(KeyModifiers::CONTROL) => s.push(c),
        KeyCode::Backspace => {
            s.pop();
        }
        _ => return false,
    }
    true
}

#[derive(Debug)]
pub struct SampleForm {
    pub part: PartRef,
    /// `None` = add a new sample.
    pub index: Option<usize>,
    pub input: TextArea,
    /// This part's expected answer.
    pub expected: String,
    /// The sample's whole part → answer map (other parts are kept as they are).
    pub parts: std::collections::BTreeMap<u8, String>,
    /// 0 = input, 1 = expected.
    pub field: usize,
}

impl SampleForm {
    pub fn key(&mut self, k: KeyEvent) -> ModalResult {
        let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
        match k.code {
            KeyCode::Esc => return ModalResult::Close(vec![]),
            KeyCode::Char('s') if ctrl => return ModalResult::Close(vec![self.save()]),
            KeyCode::Tab | KeyCode::BackTab => self.field = 1 - self.field,
            KeyCode::Enter if self.field == 1 => return ModalResult::Close(vec![self.save()]),
            _ if self.field == 0 => {
                self.input.key(k);
            }
            _ => {
                edit_line(&mut self.expected, k);
            }
        }
        ModalResult::Stay
    }
    fn save(&self) -> Effect {
        let mut expected = self.parts.clone();
        expected.insert(self.part.part, self.expected.trim().to_string());
        Effect::Send(Command::SetSample {
            puzzle: self.part.puzzle.clone(),
            index: self.index,
            sample: Sample { input: self.input.text(), expected, source: SampleSource::User, replaces: None },
        })
    }
}

#[derive(Debug)]
pub struct ScaffoldForm {
    pub templates: Vec<String>,
    pub template: usize,
    pub name: String,
    /// Parent folder; the solution goes to `<location>/<name>`. Empty: the configured default.
    pub location: String,
    pub event: String,
    pub year: String,
    pub day: String,
    pub parts: String,
    /// Parts a puzzle has (for the suggested name: all selected → `2025-day03`).
    pub parts_per_puzzle: u8,
    /// The name is the suggestion: it follows year/day/parts, and the first typed character
    /// replaces it.
    pub name_auto: bool,
    /// Index into [`SCAFFOLD_FIELDS`].
    pub field: usize,
    pub error: Option<String>,
}

pub const SCAFFOLD_FIELDS: [&str; 6] = ["template", "name", "location", "year", "day", "parts"];

impl ScaffoldForm {
    /// The suggested name for the current year, day and parts ([`default_name`]), if they parse.
    pub fn suggestion(&self) -> Option<String> {
        let year: u32 = self.year.trim().parse().ok()?;
        let day: u32 = self.day.trim().parse().ok()?;
        let parts = parse_parts(&self.parts).ok()?;
        Some(default_name(year, day, &parts, self.parts_per_puzzle))
    }

    /// The name to use: the typed one, else the suggestion.
    fn effective_name(&self) -> String {
        let typed = self.name.trim();
        if typed.is_empty() { self.suggestion().unwrap_or_default() } else { typed.to_string() }
    }

    /// The folder the solution will be created in (`None`: the configured default + name).
    pub fn target(&self) -> Option<std::path::PathBuf> {
        let loc = self.location.trim();
        (!loc.is_empty()).then(|| adv_core::config::expand_home(loc).join(self.effective_name()))
    }

    /// Refresh the name from the day and parts while it is still the suggestion.
    pub fn suggest_name(&mut self) {
        if self.name_auto {
            self.name = self.suggestion().unwrap_or_default();
        }
    }

    pub fn key(&mut self, k: KeyEvent) -> ModalResult {
        match k.code {
            KeyCode::Esc => return ModalResult::Close(vec![]),
            KeyCode::Tab | KeyCode::Down => self.field = (self.field + 1) % SCAFFOLD_FIELDS.len(),
            KeyCode::BackTab | KeyCode::Up => {
                self.field = (self.field + SCAFFOLD_FIELDS.len() - 1) % SCAFFOLD_FIELDS.len()
            }
            KeyCode::Left if self.field == 0 && !self.templates.is_empty() => {
                self.template = (self.template + self.templates.len() - 1) % self.templates.len()
            }
            KeyCode::Right if self.field == 0 && !self.templates.is_empty() => {
                self.template = (self.template + 1) % self.templates.len()
            }
            KeyCode::Enter => match self.request() {
                Ok(req) => return ModalResult::Close(vec![Effect::Send(Command::Scaffold(req))]),
                Err(e) => self.error = Some(e),
            },
            _ => {
                if self.field == 1 && self.name_auto {
                    // Typing over the suggestion replaces it; Backspace edits it.
                    if matches!(k.code, KeyCode::Char(_)) && !k.modifiers.contains(KeyModifiers::CONTROL) {
                        self.name.clear();
                    }
                }
                let field = match self.field {
                    1 => &mut self.name,
                    2 => &mut self.location,
                    3 => &mut self.year,
                    4 => &mut self.day,
                    5 => &mut self.parts,
                    _ => return ModalResult::Stay,
                };
                if edit_line(field, k) {
                    match self.field {
                        // An emptied name goes back to following the suggestion (on submit).
                        1 => self.name_auto = self.name.is_empty(),
                        3..=5 => self.suggest_name(),
                        _ => {}
                    }
                }
            }
        }
        ModalResult::Stay
    }

    /// Validate the form into a request.
    pub fn request(&self) -> Result<ScaffoldRequest, String> {
        let template = self.templates.get(self.template).ok_or("no templates available")?.clone();
        let name = self.effective_name();
        if name.is_empty() {
            return Err("name is required".into());
        }
        if name.contains(['/', '\\']) {
            return Err("the name must not contain path separators".into());
        }
        let year: u32 = self.year.trim().parse().map_err(|_| "year must be a number")?;
        let day: u32 = self.day.trim().parse().map_err(|_| "day must be a number")?;
        let parts = parse_parts(&self.parts)?;
        Ok(ScaffoldRequest {
            template,
            dest: self.target(),
            name,
            event: self.event.clone(),
            year,
            day,
            parts,
            parse_hint: None,
        })
    }
}

/// The year (set) picker: every set of the tree, narrowed by a typed filter, scrolled so the
/// cursor stays visible. Sources other than Advent of Code may have hundreds of sets, so it is
/// sized to the terminal rather than to the item count.
///
/// Keys: ↑/↓ move, PgUp/PgDn move a page, Home/End first/last, `>`/`<` newer/older (up/down,
/// as the list is newest first), Enter shows the selected set, Esc clears the filter (or closes
/// when it is empty). Every other printable character, including `y`, `q`, `j` and `k`, extends
/// the filter; Backspace edits it.
#[derive(Debug, Default)]
pub struct YearPicker {
    /// All sets, newest first ([`adv_app::days::sets`]); refreshed when the tree changes.
    pub items: Vec<adv_app::days::SetEntry>,
    /// Case-insensitive substring of the label.
    pub filter: String,
    /// Index into [`visible`](Self::visible).
    pub cursor: usize,
    /// First visible row (clamped by the renderer).
    pub offset: usize,
    /// Rows the last draw showed (the PgUp/PgDn step).
    pub page: usize,
}

impl YearPicker {
    /// A picker over `items` with the cursor on `current` (if present).
    pub fn new(items: Vec<adv_app::days::SetEntry>, current: Option<u32>) -> Self {
        let mut p = Self { items, page: 10, ..Self::default() };
        p.refilter(current);
        p
    }

    fn matches(&self, e: &adv_app::days::SetEntry) -> bool {
        self.filter.is_empty() || e.label.to_lowercase().contains(&self.filter.to_lowercase())
    }

    /// Indices into `items` that match the filter, in order.
    pub fn visible(&self) -> Vec<usize> {
        self.items.iter().enumerate().filter(|(_, e)| self.matches(e)).map(|(i, _)| i).collect()
    }

    /// The entry under the cursor.
    pub fn selected(&self) -> Option<&adv_app::days::SetEntry> {
        self.visible().get(self.cursor).map(|&i| &self.items[i])
    }

    /// Replace the items (the tree changed), keeping the cursor on the same set.
    pub fn set_items(&mut self, items: Vec<adv_app::days::SetEntry>) {
        let keep = self.selected().map(|e| e.set);
        self.items = items;
        self.refilter(keep);
    }

    /// Put the cursor on `keep` if it is visible, else clamp it.
    fn refilter(&mut self, keep: Option<u32>) {
        let vis = self.visible();
        self.cursor = keep
            .and_then(|set| vis.iter().position(|&i| self.items[i].set == set))
            .unwrap_or(self.cursor)
            .min(vis.len().saturating_sub(1));
    }

    /// Move the cursor by `d` rows (clamped).
    pub fn move_by(&mut self, d: i64) {
        let n = self.visible().len();
        self.cursor = (self.cursor as i64 + d).clamp(0, n.saturating_sub(1) as i64) as usize;
    }

    pub fn key(&mut self, k: KeyEvent) -> ModalResult {
        let page = self.page.max(1) as i64;
        match k.code {
            KeyCode::Esc if !self.filter.is_empty() => {
                let keep = self.selected().map(|e| e.set);
                self.filter.clear();
                self.refilter(keep);
            }
            KeyCode::Esc => return ModalResult::Close(vec![]),
            KeyCode::Enter => {
                if let Some(e) = self.selected() {
                    return ModalResult::Year(e.set);
                }
            }
            KeyCode::Up | KeyCode::Char('>') => self.move_by(-1),
            KeyCode::Down | KeyCode::Char('<') => self.move_by(1),
            KeyCode::PageUp => self.move_by(-page),
            KeyCode::PageDown => self.move_by(page),
            KeyCode::Home => self.cursor = 0,
            KeyCode::End => self.move_by(i64::MAX / 2),
            KeyCode::Backspace => {
                let keep = self.selected().map(|e| e.set);
                self.filter.pop();
                self.refilter(keep);
            }
            KeyCode::Char(c) if !k.modifiers.contains(KeyModifiers::CONTROL) && !c.is_control() => {
                let keep = self.selected().map(|e| e.set);
                self.filter.push(c);
                self.cursor = 0;
                self.refilter(keep);
            }
            _ => {}
        }
        ModalResult::Stay
    }
}

impl Modal {
    /// Handle a key; `Close` means the caller drops the modal and runs the effects.
    pub fn key(&mut self, k: KeyEvent) -> ModalResult {
        match self {
            Modal::Help => match k.code {
                KeyCode::Esc | KeyCode::Char('?') | KeyCode::Char('q') | KeyCode::Enter => ModalResult::Close(vec![]),
                _ => ModalResult::Stay,
            },
            Modal::Confirm { on_yes, .. } => match k.code {
                KeyCode::Char('y') | KeyCode::Char('Y') | KeyCode::Enter => ModalResult::Close(std::mem::take(on_yes)),
                KeyCode::Char('n') | KeyCode::Char('N') | KeyCode::Esc | KeyCode::Char('q') => {
                    ModalResult::Close(vec![])
                }
                _ => ModalResult::Stay,
            },
            Modal::Picker { part, items, cursor } => match k.code {
                KeyCode::Esc | KeyCode::Char('q') => ModalResult::Close(vec![]),
                KeyCode::Up => {
                    *cursor = cursor.saturating_sub(1);
                    ModalResult::Stay
                }
                KeyCode::Down => {
                    *cursor = (*cursor + 1).min(items.len().saturating_sub(1));
                    ModalResult::Stay
                }
                KeyCode::Enter => match items.get(*cursor) {
                    Some((id, _)) => ModalResult::Close(vec![Effect::Send(Command::PickSolution {
                        part: part.clone(),
                        solution: id.clone(),
                    })]),
                    None => ModalResult::Close(vec![]),
                },
                _ => ModalResult::Stay,
            },
            Modal::Scaffold(f) => f.key(k),
            Modal::Login { token, .. } => match k.code {
                KeyCode::Esc => ModalResult::Close(vec![]),
                KeyCode::Enter => {
                    let t = token.trim().to_string();
                    if t.is_empty() {
                        ModalResult::Stay
                    } else {
                        ModalResult::Close(vec![Effect::Send(Command::Login { token: t })])
                    }
                }
                _ => {
                    edit_line(token, k);
                    ModalResult::Stay
                }
            },
            Modal::Sample(f) => f.key(k),
            Modal::Years(p) => p.key(k),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(c: KeyCode) -> KeyEvent {
        KeyEvent::new(c, KeyModifiers::NONE)
    }

    #[test]
    fn textarea_edits() {
        let mut t = TextArea::default();
        for c in "ab".chars() {
            t.key(key(KeyCode::Char(c)));
        }
        t.key(key(KeyCode::Enter));
        t.key(key(KeyCode::Char('c')));
        assert_eq!(t.text(), "ab\nc\n");
        t.key(key(KeyCode::Home));
        t.key(key(KeyCode::Backspace));
        assert_eq!(t.text(), "abc\n");
        assert_eq!((t.row, t.col), (0, 2));
        let t = TextArea::from_text("1\r\n2\n");
        assert_eq!(t.lines, vec!["1", "2"]);
        assert_eq!(t.text(), "1\n2\n");
    }

    #[test]
    fn scaffold_validation() {
        let mut f = ScaffoldForm {
            templates: vec!["rust".into()],
            template: 0,
            name: String::new(),
            location: String::new(),
            event: "aoc".into(),
            year: "2025".into(),
            day: "3".into(),
            parts: "1,2".into(),
            parts_per_puzzle: 2,
            name_auto: true,
            field: 1,
            error: None,
        };
        // An empty name falls back to the suggestion.
        let ModalResult::Close(effects) = f.key(key(KeyCode::Enter)) else { panic!() };
        let [Effect::Send(Command::Scaffold(req))] = effects.as_slice() else { panic!("{effects:?}") };
        assert_eq!((req.name.as_str(), req.dest.as_ref()), ("2025-day03", None));
        // The suggestion follows the parts field.
        f.field = 5;
        f.key(key(KeyCode::Backspace));
        f.key(key(KeyCode::Backspace));
        assert_eq!(f.name, "2025-day03part1");
        // A location puts the solution at <location>/<name>.
        f.location = "/sols".into();
        let ModalResult::Close(effects) = f.key(key(KeyCode::Enter)) else { panic!() };
        let [Effect::Send(Command::Scaffold(req))] = effects.as_slice() else { panic!("{effects:?}") };
        assert_eq!(req.dest, Some(std::path::Path::new("/sols").join("2025-day03part1")));
        f.location.clear();
        f.parts = String::new();
        f.day = "x".into();
        f.name_auto = false;
        f.name.clear();
        assert!(matches!(f.key(key(KeyCode::Enter)), ModalResult::Stay));
        assert!(f.error.is_some());
        f.parts = "1,2".into();
        f.day = "3".into();
        f.field = 1;
        f.key(key(KeyCode::Char('x')));
        let ModalResult::Close(effects) = f.key(key(KeyCode::Enter)) else { panic!() };
        let [Effect::Send(Command::Scaffold(req))] = effects.as_slice() else { panic!("{effects:?}") };
        assert_eq!((req.name.as_str(), req.year, req.day, req.parts.clone()), ("x", 2025, 3, vec![1, 2]));
    }
}
