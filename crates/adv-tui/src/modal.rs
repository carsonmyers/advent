//! Modal dialogs: their state and their (pure) key handling.

use crate::app::Effect;
use adv_app::Command;
use adv_core::samples::{Sample, SampleSource};
use adv_core::scaffold::ScaffoldRequest;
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
    /// Pick the year (set) the list shows.
    Years {
        items: Vec<adv_app::days::SetEntry>,
        cursor: usize,
    },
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
    pub expected: String,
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
        let expected = self.expected.trim();
        Effect::Send(Command::SetSample {
            part: self.part.clone(),
            index: self.index,
            sample: Sample {
                input: self.input.text(),
                expected: (!expected.is_empty()).then(|| expected.to_string()),
                source: SampleSource::User,
            },
        })
    }
}

#[derive(Debug)]
pub struct ScaffoldForm {
    pub templates: Vec<String>,
    pub template: usize,
    pub name: String,
    pub event: String,
    pub year: String,
    pub day: String,
    pub parts: String,
    /// 0 template, 1 name, 2 year, 3 day, 4 parts.
    pub field: usize,
    pub error: Option<String>,
}

pub const SCAFFOLD_FIELDS: [&str; 5] = ["template", "name", "year", "day", "parts"];

impl ScaffoldForm {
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
                let field = match self.field {
                    1 => &mut self.name,
                    2 => &mut self.year,
                    3 => &mut self.day,
                    4 => &mut self.parts,
                    _ => return ModalResult::Stay,
                };
                edit_line(field, k);
            }
        }
        ModalResult::Stay
    }

    /// Validate the form into a request.
    pub fn request(&self) -> Result<ScaffoldRequest, String> {
        let template = self.templates.get(self.template).ok_or("no templates available")?.clone();
        let name = self.name.trim();
        if name.is_empty() {
            return Err("name is required".into());
        }
        let year: u32 = self.year.trim().parse().map_err(|_| "year must be a number")?;
        let day: u32 = self.day.trim().parse().map_err(|_| "day must be a number")?;
        let parts: Result<Vec<u8>, _> =
            self.parts.split([',', ' ']).filter(|s| !s.is_empty()).map(|s| s.trim().parse::<u8>()).collect();
        let parts = parts.map_err(|_| "parts must be a list like 1,2")?;
        if parts.is_empty() {
            return Err("at least one part is required".into());
        }
        Ok(ScaffoldRequest {
            template,
            name: name.to_string(),
            event: self.event.clone(),
            year,
            day,
            parts,
            dest: None,
            parse_hint: None,
        })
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
            Modal::Years { items, cursor } => match k.code {
                KeyCode::Esc | KeyCode::Char('q') | KeyCode::Char('y') => ModalResult::Close(vec![]),
                KeyCode::Up | KeyCode::Char('k') => {
                    *cursor = cursor.saturating_sub(1);
                    ModalResult::Stay
                }
                KeyCode::Down | KeyCode::Char('j') => {
                    *cursor = (*cursor + 1).min(items.len().saturating_sub(1));
                    ModalResult::Stay
                }
                KeyCode::Home => {
                    *cursor = 0;
                    ModalResult::Stay
                }
                KeyCode::End => {
                    *cursor = items.len().saturating_sub(1);
                    ModalResult::Stay
                }
                KeyCode::Enter => match items.get(*cursor) {
                    Some(e) => ModalResult::Year(e.set),
                    None => ModalResult::Close(vec![]),
                },
                _ => ModalResult::Stay,
            },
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
            event: "aoc".into(),
            year: "2025".into(),
            day: "3".into(),
            parts: "1,2".into(),
            field: 1,
            error: None,
        };
        assert!(matches!(f.key(key(KeyCode::Enter)), ModalResult::Stay));
        assert!(f.error.as_deref().unwrap().contains("name"));
        f.key(key(KeyCode::Char('x')));
        let ModalResult::Close(effects) = f.key(key(KeyCode::Enter)) else { panic!() };
        let [Effect::Send(Command::Scaffold(req))] = effects.as_slice() else { panic!("{effects:?}") };
        assert_eq!((req.name.as_str(), req.year, req.day, req.parts.clone()), ("x", 2025, 3, vec![1, 2]));
    }
}
