//! The configuration window: every level's file (with buttons to create it, open it, open it
//! with another app, show it in the file manager or open a terminal there), the values in effect
//! and where they come from, the solution directories of every level, and the remembered
//! solutions.
//!
//! Values are not edited here (that is `adv config set` or the file itself); solution
//! directories are, since the GUI adds them too. Edits go through `adv_core::config` and are
//! written at once; the caller then reloads the engine ([`ConfigOutput::reload`]).

use crate::logic::Tone;
use crate::os;
use adv_core::Project;
use adv_core::config::{CONFIG_KEYS, ConfigLevel, display_value};
use egui::RichText;
use std::path::{Path, PathBuf};

pub struct ConfigWindow {
    /// The project as last read from disk (refreshed after every edit and on Reload).
    project: Project,
    remembered: Vec<PathBuf>,
    /// The level "Add folder…" writes to.
    add_level: ConfigLevel,
    message: Option<(String, Tone)>,
    /// Show the remembered solutions with a Forget button (needs a running engine).
    can_forget: bool,
}

/// What the window asks of its owner after a frame.
#[derive(Debug, Default)]
pub struct ConfigOutput {
    /// The configuration files changed: reload the engine's configuration.
    pub reload: bool,
    /// Forget these remembered solutions (`Command::ForgetSolution`).
    pub forget: Vec<PathBuf>,
    /// The window was closed.
    pub closed: bool,
}

impl ConfigWindow {
    pub fn new(project: Project, can_forget: bool) -> Self {
        let add_level = project.default_level();
        let mut w = Self { project, remembered: Vec::new(), add_level, message: None, can_forget };
        w.refresh();
        w
    }

    /// The project as the window last read it.
    pub fn project(&self) -> &Project {
        &self.project
    }

    /// Re-read the configuration and the remembered solutions.
    pub fn refresh(&mut self) {
        if let Err(e) = self.project.reload() {
            self.message = Some((format!("the configuration does not load: {e}"), Tone::Bad));
        }
        self.remembered =
            adv_core::state::State::load(&self.project.state_path()).map(|s| s.known_solutions).unwrap_or_default();
    }

    /// The remembered solution was forgotten by the engine: drop it from the list.
    pub fn forgotten(&mut self, dir: &Path) {
        self.remembered.retain(|k| !k.starts_with(dir));
    }

    fn report(&mut self, r: Result<String, String>) {
        self.message = Some(match r {
            Ok(m) => (m, Tone::Good),
            Err(e) => (e, Tone::Bad),
        });
    }

    /// Add `dir` (created if missing) to `level`'s solution directories.
    pub fn add_dir(&mut self, dir: &Path, level: ConfigLevel) -> Result<String, String> {
        add_solution_dir(&mut self.project, dir, level)
    }

    pub fn ui(&mut self, ctx: &egui::Context) -> ConfigOutput {
        let mut out = ConfigOutput::default();
        let mut open = true;
        egui::Window::new("Configuration")
            .id(egui::Id::unique("adv-config-window"))
            .open(&mut open)
            .default_size([780.0, (ctx.content_rect().height() * 0.85).max(300.0)])
            .resizable(true)
            .collapsible(false)
            .vscroll(true)
            .show(ctx, |ui| self.body(ui, &mut out));
        out.closed = !open;
        out
    }

    fn body(&mut self, ui: &mut egui::Ui, out: &mut ConfigOutput) {
        ui.label(
            "adv reads up to three files; for each key the most specific one that sets it wins: \
             local (this project) > user > system > built-in default.",
        );
        ui.add_space(6.0);

        // ------------------------------------------------ levels
        ui.heading("Files");
        let mut action: Option<Result<String, String>> = None;
        let mut created = false;
        for level in [ConfigLevel::Local, ConfigLevel::User, ConfigLevel::System] {
            ui.add_space(4.0);
            let Some(layer) = self.project.layer(level).cloned() else {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(level.name()).strong());
                    ui.weak("not in a local project (run `adv init` in a folder to make one)");
                });
                continue;
            };
            ui.horizontal(|ui| {
                ui.label(RichText::new(level.name()).strong());
                if !layer.exists {
                    ui.weak("no file yet: defaults and the other levels apply");
                } else if !self.project.level_writable(level) {
                    ui.weak("read-only for you");
                }
            });
            path_label(ui, &layer.path, true);
            ui.horizontal(|ui| {
                if !layer.exists {
                    if ui
                        .button("Create")
                        .on_hover_text("write the file with every key listed, commented out")
                        .clicked()
                    {
                        action = Some(match self.project.create_level_file(level) {
                            Ok(_) => {
                                created = true;
                                Ok(format!("created {}", layer.path.display()))
                            }
                            Err(e) => Err(e.to_string()),
                        });
                    }
                } else {
                    file_buttons(ui, &layer.path, &mut action);
                }
                let dir = layer.path.parent().map(Path::to_path_buf);
                let dir_exists = dir.as_ref().is_some_and(|d| d.is_dir());
                if ui
                    .add_enabled(dir_exists, egui::Button::new("Terminal"))
                    .on_hover_text("open a terminal in this file's folder")
                    .clicked()
                    && let Some(d) = &dir
                {
                    action = Some(os::open_terminal(d).map(|_| String::new()));
                }
            });
        }
        // Launching something reports only failures; file edits report what they did.
        match action {
            Some(Ok(m)) if m.is_empty() => {}
            Some(r) => self.report(r),
            None => {}
        }
        if created {
            self.refresh();
        }
        for l in &self.project.layers {
            for k in &l.unknown_keys {
                ui.colored_label(
                    ui.visuals().warn_fg_color,
                    format!("unknown key `{k}` in the {} level is ignored", l.level),
                );
            }
        }

        // ------------------------------------------------ values
        ui.add_space(8.0);
        egui::CollapsingHeader::new(RichText::new("Settings in effect").heading()).default_open(true).show(ui, |ui| {
            egui::Grid::new("adv-config-values").num_columns(3).spacing([12.0, 4.0]).striped(true).show(ui, |ui| {
                for spec in CONFIG_KEYS {
                    ui.label(RichText::new(spec.key).monospace()).on_hover_text(spec.doc);
                    ui.weak(self.project.origin(spec.key).map_or("default", ConfigLevel::name));
                    let value =
                        self.project.value(spec.key).map(|v| display_value(&v)).unwrap_or_else(|| "(unset)".into());
                    ui.add(egui::Label::new(RichText::new(value).monospace()).wrap_mode(egui::TextWrapMode::Extend));
                    ui.end_row();
                }
            });
            ui.weak(
                "Change values in the files above, or with `adv config set <key> <value> --local|--user|--system`.",
            );
        });

        // ------------------------------------------------ solution directories
        ui.add_space(8.0);
        ui.heading("Solution directories");
        let in_effect = self.project.origin("solution_roots");
        let mut remove: Option<(ConfigLevel, PathBuf)> = None;
        let entries = self.project.solution_roots_by_level();
        if entries.is_empty() {
            let note = if self.project.solution_roots().is_empty() {
                "none yet: add one below".to_string()
            } else {
                "only the built-in default (`solutions` in the project)".to_string()
            };
            ui.weak(note);
            for r in self.project.solution_roots() {
                path_label(ui, &r, true);
            }
        }
        for (level, _raw, resolved) in &entries {
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(self.project.level_writable(*level), egui::Button::new("Remove"))
                    .on_hover_text("stop searching it (nothing is deleted)")
                    .clicked()
                {
                    remove = Some((*level, resolved.clone()));
                }
                let mut tag = level.name().to_string();
                if Some(*level) != in_effect {
                    tag.push_str(", overridden");
                }
                if !resolved.is_dir() {
                    tag.push_str(", missing");
                }
                ui.weak(format!("[{tag}]"));
                path_label(ui, resolved, Some(*level) == in_effect);
            });
        }
        if let Some((level, dir)) = remove {
            let r = self
                .project
                .remove_solution_root(&dir, Some(level))
                .map(|_| format!("removed {} from the {level} level", dir.display()))
                .map_err(|e| e.to_string());
            out.reload |= r.is_ok();
            self.report(r);
        }
        ui.horizontal(|ui| {
            let writable: Vec<ConfigLevel> =
                self.project.levels().into_iter().rev().filter(|l| self.project.level_writable(*l)).collect();
            if !writable.contains(&self.add_level)
                && let Some(l) = writable.first()
            {
                self.add_level = *l;
            }
            if ui.add_enabled(!writable.is_empty(), egui::Button::new("Add folder…")).clicked()
                && let Some(dir) = rfd::FileDialog::new().set_title("Add a solution directory").pick_folder()
            {
                let level = self.add_level;
                let r = self.add_dir(&dir, level);
                out.reload |= r.is_ok();
                self.report(r);
            }
            ui.label("to the");
            egui::ComboBox::from_id_salt("adv-config-add-level").selected_text(self.add_level.name()).show_ui(
                ui,
                |ui| {
                    for l in &writable {
                        ui.selectable_value(&mut self.add_level, *l, l.name());
                    }
                },
            );
            ui.label("level");
        });

        // ------------------------------------------------ remembered solutions
        if self.can_forget && !self.remembered.is_empty() {
            ui.add_space(8.0);
            ui.heading("Remembered solutions");
            ui.weak("Created outside the solution directories or added with “Open folder…”.");
            for k in &self.remembered {
                ui.horizontal(|ui| {
                    if ui.button("Forget").on_hover_text("stop listing it (nothing is deleted)").clicked() {
                        out.forget.push(k.clone());
                    }
                    if !k.is_dir() {
                        ui.weak("[missing]");
                    }
                    path_label(ui, k, k.is_dir());
                });
            }
        }

        // ------------------------------------------------ footer
        ui.add_space(8.0);
        ui.separator();
        ui.horizontal(|ui| {
            if ui.button("⟳ Reload").on_hover_text("re-read the files (after editing them elsewhere)").clicked() {
                self.refresh();
                out.reload = true;
                self.message = Some(("reloaded".into(), Tone::Neutral));
            }
            if let Some((m, tone)) = &self.message {
                ui.colored_label(crate::tone_color(ui, *tone), m.as_str());
            }
        });
        if out.reload {
            self.refresh();
        }
    }
}

/// A path in monospace that never wraps (long paths run past the edge; the window scrolls).
fn path_label(ui: &mut egui::Ui, path: &Path, strong: bool) {
    let mut text = RichText::new(path.display().to_string()).monospace();
    if !strong {
        text = text.weak();
    }
    ui.add(egui::Label::new(text).wrap_mode(egui::TextWrapMode::Extend));
}

/// Add `dir` (created if missing) to `level`'s solution directories, creating the level's file
/// when needed. The message says what happened, including when a more specific level's list
/// is the one in effect.
pub fn add_solution_dir(project: &mut Project, dir: &Path, level: ConfigLevel) -> Result<String, String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("could not create {}: {e}", dir.display()))?;
    let added = project.add_solution_root(dir, level).map_err(|e| e.to_string())?;
    let mut msg = if added {
        format!("added {} to the {level} configuration", dir.display())
    } else {
        format!("{} is already a solution directory in the {level} configuration", dir.display())
    };
    if let Some(o) = project.origin("solution_roots")
        && o > level
    {
        msg.push_str(&format!(" (the {o} configuration's list applies here)"));
    }
    Ok(msg)
}

/// Open / Open with… / Show in folder for an existing file. Errors go to `action`.
pub fn file_buttons(ui: &mut egui::Ui, path: &Path, action: &mut Option<Result<String, String>>) {
    if ui.button("Open").on_hover_text("open with the default app").clicked() {
        *action = Some(os::open_default(path).map(|_| String::new()));
    }
    if let Some(label) = os::open_with_label(os::Platform::current())
        && ui.button(label).clicked()
    {
        *action = Some(os::open_with(path).map(|_| String::new()));
    }
    if ui.button("Show in folder").clicked() {
        *action = Some(os::reveal(path).map(|_| String::new()));
    }
}
