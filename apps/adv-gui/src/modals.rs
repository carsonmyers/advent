//! Modal dialogs: submit confirmation, scaffolding a new solution, and login.
//!
//! Each dialog is plain data plus a `ui` function returning [`DialogResult`]; the app decides
//! what to send. Only the submit dialog's **Confirm** produces a `Command::Submit`.

use adv_app::{Command, NewSolutionDefaults};
use adv_core::config::expand_home;
use adv_core::scaffold::{ScaffoldRequest, default_name};
use adv_core::{PartRef, PuzzleId};
use egui::{Id, Modal, RichText};
use std::path::PathBuf;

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

// ------------------------------------------------------------------ empty folder

/// "Open folder…" found no solution in a folder: add it as a solution directory (at a level),
/// create a new solution in it, or cancel.
#[derive(Debug, Clone, PartialEq)]
pub struct EmptyFolderDialog {
    pub dir: PathBuf,
    /// Writable levels, most specific first.
    pub levels: Vec<adv_core::config::ConfigLevel>,
    pub level: adv_core::config::ConfigLevel,
}

#[derive(Debug, Clone, PartialEq)]
pub enum EmptyFolderChoice {
    Open,
    Cancel,
    AddAsDirectory(adv_core::config::ConfigLevel),
    NewSolution,
}

impl EmptyFolderDialog {
    pub fn new(dir: PathBuf, project: &adv_core::Project) -> Self {
        let levels: Vec<_> = project.levels().into_iter().rev().filter(|l| project.level_writable(*l)).collect();
        let level = if levels.contains(&project.default_level()) {
            project.default_level()
        } else {
            levels.first().copied().unwrap_or(project.default_level())
        };
        Self { dir, levels, level }
    }

    pub fn ui(&mut self, ctx: &egui::Context) -> EmptyFolderChoice {
        let mut result = EmptyFolderChoice::Open;
        let resp = Modal::new(Id::unique("adv-empty-folder-modal")).show(ctx, |ui| {
            ui.set_width(460.0);
            ui.heading("No solutions in this folder");
            ui.label(RichText::new(self.dir.display().to_string()).monospace());
            ui.add_space(6.0);
            ui.label("There is no adv.toml in it or below it.");
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                let add = ui
                    .add_enabled(
                        !self.levels.is_empty(),
                        egui::Button::new(RichText::new("Add as solution directory").strong()),
                    )
                    .on_hover_text("search it for solutions from now on; new solutions can go there");
                if add.clicked() {
                    result = EmptyFolderChoice::AddAsDirectory(self.level);
                }
                ui.label("in the");
                egui::ComboBox::from_id_salt("adv-empty-folder-level").selected_text(self.level.name()).show_ui(
                    ui,
                    |ui| {
                        for l in &self.levels {
                            ui.selectable_value(&mut self.level, *l, l.name());
                        }
                    },
                );
                ui.label("configuration");
            });
            ui.add_space(4.0);
            if ui
                .button("New solution here…")
                .on_hover_text("create a solution from a template in this folder")
                .clicked()
            {
                result = EmptyFolderChoice::NewSolution;
            }
            ui.add_space(8.0);
            if ui.button("Cancel").clicked() {
                result = EmptyFolderChoice::Cancel;
            }
        });
        if result == EmptyFolderChoice::Open && resp.should_close() {
            result = EmptyFolderChoice::Cancel;
        }
        result
    }
}

// ------------------------------------------------------------------ scaffold

/// The new-solution dialog, laid out like an IDE's "new project": a template (language), a name,
/// and a location (parent folder). The solution is created in `<location>/<folder>`, where the
/// folder name follows the name unless edited. The engine remembers the template and location
/// for the next dialog ([`adv_app::AppCore::new_solution_defaults`]).
#[derive(Debug, Clone, PartialEq)]
pub struct ScaffoldDialog {
    pub templates: Vec<String>,
    pub template: usize,
    pub name: String,
    /// Whether the user edited the name (otherwise it follows the year, day and parts).
    pub name_edited: bool,
    /// Folder name inside `location`.
    pub folder: String,
    /// Whether the user edited the folder name (otherwise it follows the name).
    pub folder_edited: bool,
    /// Parent folder (absolute; `~/` allowed).
    pub location: String,
    pub event: String,
    pub year: u32,
    pub day: u32,
    /// One flag per part (index 0 = part 1).
    pub parts: Vec<bool>,
    pub error: Option<String>,
}

impl ScaffoldDialog {
    /// Defaults: the remembered template (else the first), the remembered location, year/day of
    /// `id`, all parts (or only `part`), and a name from [`default_name`] (`2025-day03`,
    /// `2025-day03part2`).
    pub fn new(
        templates: Vec<String>,
        id: &PuzzleId,
        part: Option<u8>,
        parts_per_puzzle: u8,
        defaults: &NewSolutionDefaults,
    ) -> Self {
        let parts = (1..=parts_per_puzzle.max(1)).map(|p| part.is_none_or(|x| x == p)).collect();
        let mut d = Self {
            template: defaults.template_index(&templates),
            templates,
            name: String::new(),
            name_edited: false,
            folder: String::new(),
            folder_edited: false,
            location: defaults.parent.as_ref().map(|p| p.display().to_string()).unwrap_or_default(),
            event: id.event.as_str().to_string(),
            year: id.set,
            day: id.puzzle,
            parts,
            error: None,
        };
        d.suggest_name();
        d
    }

    fn selected_parts(&self) -> Vec<u8> {
        self.parts.iter().enumerate().filter(|(_, on)| **on).map(|(i, _)| i as u8 + 1).collect()
    }

    /// Re-derive the name from the year, day and parts unless the user typed one (and the
    /// folder from the name unless the user typed one).
    fn suggest_name(&mut self) {
        if !self.name_edited {
            self.name = default_name(self.year, self.day, &self.selected_parts(), self.parts.len() as u8);
        }
        self.follow_name();
    }

    fn follow_name(&mut self) {
        if !self.folder_edited {
            self.folder = self.name.trim().to_string();
        }
    }

    /// The directory the solution would be created in (`None` without a location).
    pub fn target(&self) -> Option<PathBuf> {
        let loc = self.location.trim();
        (!loc.is_empty()).then(|| expand_home(loc).join(self.folder.trim()))
    }

    /// The request to send, or a validation message.
    pub fn request(&self) -> Result<ScaffoldRequest, String> {
        let template = self.templates.get(self.template).ok_or("no template selected (add one under templates/)")?;
        let name = self.name.trim();
        if name.is_empty() {
            return Err("the name must not be empty".into());
        }
        let folder = self.folder.trim();
        if folder.is_empty() || folder.contains(['/', '\\']) || folder == "." || folder == ".." {
            return Err("the folder name must be a single, non-empty folder name".into());
        }
        let dest = self.target().ok_or("choose a location (the folder to create the solution in)")?;
        if !dest.is_absolute() {
            return Err("the location must be an absolute path".into());
        }
        if dest.read_dir().is_ok_and(|mut d| d.next().is_some()) {
            return Err(format!("{} already exists and is not empty", dest.display()));
        }
        let parts = self.selected_parts();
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
            dest: Some(dest),
            parse_hint: None,
        })
    }

    pub fn ui(&mut self, ctx: &egui::Context) -> DialogResult {
        let mut result = DialogResult::Open;
        let resp = Modal::new(Id::unique("adv-scaffold-modal")).show(ctx, |ui| {
            ui.set_width(520.0);
            ui.heading("New solution");
            ui.add_space(4.0);
            egui::Grid::new("scaffold-grid").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                ui.label("Template");
                let current = self.templates.get(self.template).cloned().unwrap_or_else(|| "(none)".into());
                egui::ComboBox::from_id_salt("scaffold-template").selected_text(current).show_ui(ui, |ui| {
                    for (i, t) in self.templates.iter().enumerate() {
                        ui.selectable_value(&mut self.template, i, t);
                    }
                });
                ui.end_row();

                ui.label("Name");
                if ui.add(egui::TextEdit::singleline(&mut self.name).desired_width(f32::INFINITY)).changed() {
                    // Clearing the field hands the name back to the suggestion.
                    self.name_edited = !self.name.trim().is_empty();
                    if self.name_edited {
                        self.follow_name();
                    } else {
                        self.suggest_name();
                    }
                }
                ui.end_row();

                ui.label("Location");
                ui.horizontal(|ui| {
                    let browse = ui.button("Browse…");
                    ui.add(egui::TextEdit::singleline(&mut self.location).desired_width(f32::INFINITY));
                    if browse.clicked() {
                        let mut dialog = rfd::FileDialog::new().set_title("Location for the new solution");
                        let start = expand_home(self.location.trim());
                        if start.is_dir() {
                            dialog = dialog.set_directory(start);
                        }
                        if let Some(dir) = dialog.pick_folder() {
                            self.location = dir.display().to_string();
                        }
                    }
                });
                ui.end_row();

                ui.label("Folder name");
                if ui.add(egui::TextEdit::singleline(&mut self.folder).desired_width(f32::INFINITY)).changed() {
                    // Clearing it makes it follow the name again.
                    self.folder_edited = !self.folder.trim().is_empty();
                    self.follow_name();
                }
                ui.end_row();

                ui.label("Year");
                let mut changed = ui.add(egui::DragValue::new(&mut self.year).range(2015..=2100)).changed();
                ui.end_row();
                ui.label("Day");
                changed |= ui.add(egui::DragValue::new(&mut self.day).range(1..=31)).changed();
                ui.end_row();
                ui.label("Parts");
                ui.horizontal(|ui| {
                    for (i, on) in self.parts.iter_mut().enumerate() {
                        changed |= ui.checkbox(on, format!("{}", i + 1)).changed();
                    }
                });
                ui.end_row();
                if changed {
                    self.suggest_name();
                }
            });
            ui.add_space(4.0);
            match self.target() {
                Some(t) => ui.weak(format!("Creates {}", t.display())),
                None => ui.weak("Choose a location."),
            };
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
        let tmp = tempfile::tempdir().unwrap();
        let id = PuzzleId::aoc(2025, 3);
        let defaults = NewSolutionDefaults { template: Some("go".into()), parent: Some(tmp.path().to_path_buf()) };
        let mut d = ScaffoldDialog::new(vec!["rust".into(), "go".into()], &id, Some(2), 2, &defaults);
        assert_eq!(d.parts, vec![false, true]);
        assert_eq!(
            (d.year, d.day, d.name.as_str(), d.folder.as_str()),
            (2025, 3, "2025-day03part2", "2025-day03part2")
        );
        let req = d.request().unwrap();
        assert_eq!(req.template, "go", "the remembered template is preselected");
        assert_eq!(req.dest, Some(tmp.path().join("2025-day03part2")));
        assert_eq!(req.parts, vec![2]);
        assert_eq!(req.event, "aoc");

        // The folder follows the name until it is edited.
        d.name = "fast".into();
        d.name_edited = true;
        d.follow_name();
        assert_eq!(d.target(), Some(tmp.path().join("fast")));
        d.folder = "fast-bfs".into();
        d.folder_edited = true;
        d.name = "faster".into();
        d.follow_name();
        assert_eq!(d.request().unwrap().dest, Some(tmp.path().join("fast-bfs")));

        // A non-empty target folder is refused.
        std::fs::create_dir_all(tmp.path().join("fast-bfs/x")).unwrap();
        assert!(d.request().unwrap_err().contains("not empty"));
        d.folder = "a/b".into();
        assert!(d.request().unwrap_err().contains("folder name"));
        d.folder = "ok".into();
        d.parts = vec![false, false];
        assert!(d.request().unwrap_err().contains("part"));
        d.parts = vec![true, true];
        d.name = "  ".into();
        assert!(d.request().is_err());
        d.name = "n".into();
        d.location = String::new();
        assert!(d.request().unwrap_err().contains("location"));

        let all = ScaffoldDialog::new(vec![], &id, None, 2, &NewSolutionDefaults::default());
        assert_eq!(all.parts, vec![true, true]);
        assert_eq!((all.template, all.name.as_str(), all.location.as_str()), (0, "2025-day03", ""));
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
