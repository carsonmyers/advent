//! Modal dialogs: submit confirmation, scaffolding a new solution, and login.
//!
//! Each dialog is plain data plus a `ui` function returning [`DialogResult`]; the app decides
//! what to send. Only the submit dialog's **Confirm** produces a `Command::Submit`.

use adv_app::Command;
use adv_core::scaffold::ScaffoldRequest;
use adv_core::{PartRef, PuzzleId};
use egui::{Id, Modal, RichText};

/// Page opened by "Open login page".
pub const AOC_LOGIN_URL: &str = "https://adventofcode.com/auth/login";

#[derive(Debug)]
pub enum DialogResult {
    /// Keep the dialog open.
    Open,
    /// Close without doing anything.
    Cancel,
    /// Close and send this command.
    Send(Command),
}

// ------------------------------------------------------------------ submit

#[derive(Debug, Clone, PartialEq)]
pub struct SubmitDialog {
    pub part: PartRef,
    pub answer: String,
    /// `Year 2025 · Day 1: Title`
    pub title: String,
}

impl SubmitDialog {
    pub fn command(&self) -> Command {
        Command::Submit { part: self.part.clone(), answer: self.answer.clone() }
    }

    pub fn ui(&self, ctx: &egui::Context) -> DialogResult {
        let mut result = DialogResult::Open;
        let resp = Modal::new(Id::unique("adv-submit-modal")).show(ctx, |ui| {
            ui.set_width(360.0);
            ui.heading("Submit answer?");
            ui.label(&self.title);
            ui.add_space(6.0);
            egui::Grid::new("submit-grid").num_columns(2).show(ui, |ui| {
                ui.label("Part");
                ui.label(RichText::new(self.part.part.to_string()).strong());
                ui.end_row();
                ui.label("Answer");
                ui.label(RichText::new(&self.answer).monospace().strong());
                ui.end_row();
            });
            ui.add_space(6.0);
            ui.weak("This sends the answer to the puzzle site. Wrong answers may impose a wait.");
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button(RichText::new("Confirm submit").strong()).clicked() {
                    result = DialogResult::Send(self.command());
                }
                if ui.button("Cancel").clicked() {
                    result = DialogResult::Cancel;
                }
            });
        });
        if matches!(result, DialogResult::Open) && resp.should_close() {
            result = DialogResult::Cancel;
        }
        result
    }
}

// ------------------------------------------------------------------ scaffold

#[derive(Debug, Clone, PartialEq)]
pub struct ScaffoldDialog {
    pub templates: Vec<String>,
    pub template: usize,
    pub name: String,
    /// Whether the user edited the name (otherwise it follows the template).
    pub name_edited: bool,
    pub event: String,
    pub year: u32,
    pub day: u32,
    /// One flag per part (index 0 = part 1).
    pub parts: Vec<bool>,
    pub error: Option<String>,
}

impl ScaffoldDialog {
    /// Defaults: the first template, its name, year/day of `id`, all parts (or only `part`).
    pub fn new(templates: Vec<String>, id: &PuzzleId, part: Option<u8>, parts_per_puzzle: u8) -> Self {
        let name = templates.first().cloned().unwrap_or_default();
        let parts = (1..=parts_per_puzzle.max(1)).map(|p| part.is_none_or(|x| x == p)).collect();
        Self {
            templates,
            template: 0,
            name,
            name_edited: false,
            event: id.event.as_str().to_string(),
            year: id.set,
            day: id.puzzle,
            parts,
            error: None,
        }
    }

    /// The request to send, or a validation message.
    pub fn request(&self) -> Result<ScaffoldRequest, String> {
        let template = self.templates.get(self.template).ok_or("no template selected (add one under templates/)")?;
        let name = self.name.trim();
        if name.is_empty() {
            return Err("the name must not be empty".into());
        }
        if name.contains(['/', '\\']) {
            return Err("the name must not contain path separators".into());
        }
        let parts: Vec<u8> = self.parts.iter().enumerate().filter(|(_, on)| **on).map(|(i, _)| i as u8 + 1).collect();
        if parts.is_empty() {
            return Err("select at least one part".into());
        }
        if self.day == 0 {
            return Err("the day must be at least 1".into());
        }
        Ok(ScaffoldRequest {
            template: template.clone(),
            name: name.to_string(),
            event: self.event.clone(),
            year: self.year,
            day: self.day,
            parts,
            dest: None,
            parse_hint: None,
        })
    }

    pub fn ui(&mut self, ctx: &egui::Context) -> DialogResult {
        let mut result = DialogResult::Open;
        let resp = Modal::new(Id::unique("adv-scaffold-modal")).show(ctx, |ui| {
            ui.set_width(380.0);
            ui.heading("New solution");
            ui.add_space(4.0);
            egui::Grid::new("scaffold-grid").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                ui.label("Template");
                let current = self.templates.get(self.template).cloned().unwrap_or_else(|| "(none)".into());
                egui::ComboBox::from_id_salt("scaffold-template").selected_text(current).show_ui(ui, |ui| {
                    for (i, t) in self.templates.iter().enumerate() {
                        if ui.selectable_value(&mut self.template, i, t).changed() && !self.name_edited {
                            self.name = t.clone();
                        }
                    }
                });
                ui.end_row();
                ui.label("Name");
                if ui.text_edit_singleline(&mut self.name).changed() {
                    self.name_edited = true;
                }
                ui.end_row();
                ui.label("Year");
                ui.add(egui::DragValue::new(&mut self.year).range(2015..=2100));
                ui.end_row();
                ui.label("Day");
                ui.add(egui::DragValue::new(&mut self.day).range(1..=31));
                ui.end_row();
                ui.label("Parts");
                ui.horizontal(|ui| {
                    for (i, on) in self.parts.iter_mut().enumerate() {
                        ui.checkbox(on, format!("{}", i + 1));
                    }
                });
                ui.end_row();
            });
            if self.templates.is_empty() {
                ui.colored_label(
                    ui.visuals().warn_fg_color,
                    "No templates found in the project's templates directory.",
                );
            }
            if let Some(e) = &self.error {
                ui.colored_label(ui.visuals().error_fg_color, e);
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button(RichText::new("Create").strong()).clicked() {
                    match self.request() {
                        Ok(req) => result = DialogResult::Send(Command::Scaffold(req)),
                        Err(e) => self.error = Some(e),
                    }
                }
                if ui.button("Cancel").clicked() {
                    result = DialogResult::Cancel;
                }
            });
        });
        if matches!(result, DialogResult::Open) && resp.should_close() {
            result = DialogResult::Cancel;
        }
        result
    }
}

// ------------------------------------------------------------------ login

#[derive(Debug, Clone, PartialEq)]
pub struct LoginDialog {
    pub instructions: String,
    pub token: String,
    /// Shown after a failed attempt.
    pub error: Option<String>,
    /// A `Login` was sent and we are waiting for `LoggedIn` / `Error`.
    pub pending: bool,
}

impl LoginDialog {
    pub fn new(service: &str) -> Self {
        Self { instructions: adv_auth::manual_instructions(service), token: String::new(), error: None, pending: false }
    }

    /// The command for the typed token (`None` when empty).
    pub fn command(&self) -> Option<Command> {
        let t = self.token.trim();
        (!t.is_empty()).then(|| Command::Login { token: t.to_string() })
    }

    pub fn ui(&mut self, ctx: &egui::Context) -> DialogResult {
        let mut result = DialogResult::Open;
        let resp = Modal::new(Id::unique("adv-login-modal")).show(ctx, |ui| {
            ui.set_width(520.0);
            ui.heading("Log in");
            ui.add_space(4.0);
            ui.label(RichText::new(&self.instructions).small());
            ui.add_space(6.0);
            if ui.button("Open login page").clicked() {
                ui.ctx().open_url(egui::OpenUrl::new_tab(AOC_LOGIN_URL));
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label("Session token");
                let r = ui.add(egui::TextEdit::singleline(&mut self.token).password(true).desired_width(320.0));
                if r.lost_focus()
                    && ui.input(|i| i.key_pressed(egui::Key::Enter))
                    && let Some(c) = self.command()
                {
                    result = DialogResult::Send(c);
                }
            });
            if let Some(e) = &self.error {
                ui.colored_label(ui.visuals().error_fg_color, e);
            }
            if self.pending {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.weak("validating…");
                });
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                let can = self.command().is_some() && !self.pending;
                if ui.add_enabled(can, egui::Button::new(RichText::new("Log in").strong())).clicked()
                    && let Some(c) = self.command()
                {
                    result = DialogResult::Send(c);
                }
                if ui.button("Cancel").clicked() {
                    result = DialogResult::Cancel;
                }
            });
        });
        if matches!(result, DialogResult::Open) && resp.should_close() {
            result = DialogResult::Cancel;
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scaffold_defaults_and_validation() {
        let id = PuzzleId::aoc(2025, 3);
        let mut d = ScaffoldDialog::new(vec!["rust".into(), "go".into()], &id, Some(2), 2);
        assert_eq!(d.parts, vec![false, true]);
        assert_eq!((d.year, d.day, d.name.as_str()), (2025, 3, "rust"));
        let req = d.request().unwrap();
        assert_eq!(req.template, "rust");
        assert_eq!(req.parts, vec![2]);
        assert_eq!(req.event, "aoc");
        d.parts = vec![false, false];
        assert!(d.request().unwrap_err().contains("part"));
        d.parts = vec![true, true];
        d.name = "  ".into();
        assert!(d.request().is_err());
        d.name = "a/b".into();
        assert!(d.request().is_err());
        let all = ScaffoldDialog::new(vec![], &id, None, 2);
        assert_eq!(all.parts, vec![true, true]);
        assert!(all.request().unwrap_err().contains("template"));
    }

    #[test]
    fn submit_and_login_commands() {
        let s = SubmitDialog { part: PuzzleId::aoc(2025, 1).part(1), answer: "42".into(), title: String::new() };
        assert!(matches!(s.command(), Command::Submit { answer, .. } if answer == "42"));
        let mut l = LoginDialog { instructions: String::new(), token: "  ".into(), error: None, pending: false };
        assert!(l.command().is_none());
        l.token = " abc ".into();
        assert!(matches!(l.command(), Some(Command::Login { token }) if token == "abc"));
    }
}
