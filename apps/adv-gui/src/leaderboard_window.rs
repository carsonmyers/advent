//! The private leaderboards window (🏆 in the top bar): the standings of the year the list
//! shows, one board at a time, with your row highlighted and your position on every board.
//! It asks the engine to load/refresh (`ViewLeaderboards`) when it opens and whenever its year
//! changes; the engine only fetches data older than 15 minutes, so that is always safe.

use crate::Action;
use crate::list::relative_time;
use adv_app::{BoardView, Command, LeaderboardsView, ProgressStatus};
use adv_core::leaderboard::{position_text, wait_duration};
use chrono::{DateTime, Utc};
use egui::RichText;

#[derive(Debug, Default)]
pub struct LeaderboardWindow {
    /// Index into the view's boards.
    pub board: usize,
    pub join_code: String,
    /// The year `ViewLeaderboards` was last sent for.
    requested: Option<u32>,
    /// Scroll your row into view on the next frame (after opening / switching boards).
    scroll_to_me: bool,
}

/// What the window wants this frame.
#[derive(Debug, Default)]
pub struct LbOutput {
    pub actions: Vec<Action>,
    pub closed: bool,
}

/// "#2/12", "–" (not on it), "⚠" (failed) or "…" (not loaded) for a board's selector.
pub fn board_label(b: &BoardView, view: &LeaderboardsView) -> String {
    let pos = match (b.position(view), &b.data) {
        (Some((rank, n)), _) => format!("#{rank}/{n}"),
        (None, Some(_)) => "–".into(),
        (None, None) if b.error.is_some() => "⚠".into(),
        (None, None) => "…".into(),
    };
    format!("{} · {pos}", b.board.name)
}

/// The refresh button's tooltip: how old the data is and when it can be fetched again.
pub fn refresh_hint(view: &LeaderboardsView, now: DateTime<Utc>) -> String {
    let mut s = format!("Fetch the {} standings again", view.set);
    match view.oldest() {
        Some(at) => s.push_str(&format!("\nupdated {}", relative_time(at, now))),
        None if view.listed => s.push_str("\nsome boards were never loaded"),
        None => s.push_str("\nnever loaded"),
    }
    if let Some(next) = view.next_refresh(now) {
        s.push_str(&format!(
            "\nAoC asks for at most one fetch every 15 minutes: next refresh in {}",
            wait_duration(next - now)
        ));
    }
    s
}

impl LeaderboardWindow {
    pub fn new() -> Self {
        Self { scroll_to_me: true, ..Default::default() }
    }

    /// `ViewLeaderboards(year)` once per year shown (the engine debounces the fetches).
    pub fn request(&mut self, year: u32) -> Option<Command> {
        if self.requested == Some(year) {
            return None;
        }
        self.requested = Some(year);
        self.board = 0;
        self.scroll_to_me = true;
        Some(Command::ViewLeaderboards(year))
    }

    /// Draw the window. `older`/`newer` are the neighbouring years of the list (◀ ▶), `url`
    /// gives a board's web page.
    pub fn ui(
        &mut self,
        ctx: &egui::Context,
        view: &LeaderboardsView,
        (older, newer): (Option<u32>, Option<u32>),
        url: impl Fn(&str) -> Option<String>,
    ) -> LbOutput {
        let mut out = LbOutput::default();
        let mut open = true;
        let now = Utc::now();
        let busy = view.status == ProgressStatus::Loading || view.joining;
        egui::Window::new("🏆 Leaderboards").open(&mut open).resizable(true).default_size([520.0, 520.0]).show(
            ctx,
            |ui| {
                // Year, refresh, status.
                ui.horizontal(|ui| {
                    if ui.add_enabled(older.is_some(), egui::Button::new("◀")).on_hover_text("older year").clicked()
                        && let Some(y) = older
                    {
                        out.actions.push(Action::SelectSet(y));
                    }
                    ui.label(RichText::new(view.set.to_string()).strong());
                    if ui.add_enabled(newer.is_some(), egui::Button::new("▶")).on_hover_text("newer year").clicked()
                        && let Some(y) = newer
                    {
                        out.actions.push(Action::SelectSet(y));
                    }
                    ui.separator();
                    if busy {
                        ui.spinner();
                        ui.weak(if view.joining { "joining…" } else { "refreshing…" });
                        ctx.request_repaint_after(std::time::Duration::from_millis(100));
                    } else if ui.button("⟳ Refresh").on_hover_text(refresh_hint(view, now)).clicked() {
                        out.actions.push(Action::Send(Command::RefreshLeaderboards(view.set)));
                    }
                    if let Some(at) = view.oldest()
                        && !busy
                    {
                        ui.weak(format!("updated {}", relative_time(at, now)));
                    }
                    if let ProgressStatus::Failed(e) = &view.status {
                        ui.colored_label(ui.visuals().warn_fg_color, "⚠").on_hover_text(e);
                    }
                });
                ui.separator();
                self.body(ui, view, &url);
                ui.separator();
                // Join.
                ui.horizontal(|ui| {
                    ui.label("Join with a code:");
                    let edit = ui.add(
                        egui::TextEdit::singleline(&mut self.join_code)
                            .hint_text("123456-0a1b2c3d")
                            .desired_width(160.0),
                    );
                    let code = self.join_code.trim().to_string();
                    let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    let can = !code.is_empty() && !view.joining;
                    if (ui.add_enabled(can, egui::Button::new("Join")).clicked() || (enter && can)) && can {
                        out.actions.push(Action::Send(Command::JoinLeaderboard { code, set: view.set }));
                        self.join_code.clear();
                    }
                });
            },
        );
        out.closed = !open;
        out
    }

    fn body(&mut self, ui: &mut egui::Ui, view: &LeaderboardsView, url: &impl Fn(&str) -> Option<String>) {
        if !view.listed {
            match &view.status {
                ProgressStatus::Loading | ProgressStatus::Unknown => {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.weak("loading the leaderboards you are on…");
                    });
                }
                ProgressStatus::Failed(e) => {
                    ui.colored_label(ui.visuals().error_fg_color, e);
                }
                ProgressStatus::Known => {
                    ui.weak("Not loaded: log in, then press ⟳ Refresh.");
                }
            }
            return;
        }
        if view.boards.is_empty() {
            ui.label("You aren't on any private leaderboard yet.");
            ui.weak("Paste a join code below to join one.");
            return;
        }
        self.board = self.board.min(view.boards.len() - 1);
        ui.horizontal_wrapped(|ui| {
            for (i, b) in view.boards.iter().enumerate() {
                if ui.selectable_label(i == self.board, board_label(b, view)).clicked() && i != self.board {
                    self.board = i;
                    self.scroll_to_me = true;
                }
            }
        });
        let b = &view.boards[self.board];
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("you: {}", position_text(b.position(view)))).strong());
            if let Some(u) = url(&b.board.id) {
                ui.hyperlink_to("open on the website", u);
            }
        });
        if let Some(e) = &b.error {
            ui.colored_label(ui.visuals().warn_fg_color, format!("⚠ {e}"));
        }
        let Some(data) = &b.data else {
            if b.error.is_none() {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.weak("loading the standings…");
                });
            }
            return;
        };
        let mine = data.find_me(view.me.as_deref(), view.user.as_deref()).map(|m| m.id.clone());
        let standings = data.standings();
        let scroll_to_me = std::mem::take(&mut self.scroll_to_me);
        egui::ScrollArea::vertical()
            .id_salt(("adv-lb", view.set, &b.board.id))
            .auto_shrink([false, true])
            .max_height(ui.available_height() - 40.0)
            .show(ui, |ui| {
                let highlight = ui.visuals().selection.stroke.color;
                egui::Grid::new(("adv-lb-grid", view.set, &b.board.id)).striped(true).num_columns(4).show(ui, |ui| {
                    ui.weak("#");
                    ui.weak("score");
                    ui.weak("★");
                    ui.weak("name");
                    ui.end_row();
                    for s in &standings {
                        let me = mine.as_deref() == Some(s.member.id.as_str());
                        let text = |t: String| {
                            let r = RichText::new(t);
                            if me { r.strong().color(highlight) } else { r }
                        };
                        let rank = ui.label(text(format!("{}", s.rank)));
                        ui.label(text(s.member.local_score.to_string()));
                        ui.label(text(s.member.stars.to_string()));
                        ui.label(text(if me {
                            format!("{} (you)", s.member.display_name())
                        } else {
                            s.member.display_name()
                        }));
                        ui.end_row();
                        if me && scroll_to_me {
                            rank.scroll_to_me(Some(egui::Align::Center));
                        }
                    }
                });
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use adv_core::leaderboard::{BoardRef, Leaderboard, Member};
    use std::collections::BTreeMap;

    fn view(at: Option<DateTime<Utc>>) -> LeaderboardsView {
        let member = |id: &str, score| Member {
            id: id.into(),
            name: Some(format!("n{id}")),
            local_score: score,
            stars: 1,
            last_star: None,
            days: BTreeMap::new(),
        };
        let data = Leaderboard {
            id: "1".into(),
            set: 2024,
            owner_id: "1".into(),
            members: vec![member("1", 9), member("2", 5)],
        };
        LeaderboardsView {
            set: 2024,
            listed: true,
            me: Some("2".into()),
            boards: vec![
                BoardView {
                    board: BoardRef { id: "1".into(), name: "Flock".into() },
                    data: Some(data),
                    fetched_at: at,
                    error: None,
                },
                BoardView {
                    board: BoardRef { id: "2".into(), name: "Barn".into() },
                    data: None,
                    fetched_at: None,
                    error: None,
                },
            ],
            listed_at: at,
            ..Default::default()
        }
    }

    #[test]
    fn labels_and_hints() {
        let now = Utc::now();
        let v = view(Some(now - chrono::Duration::minutes(4)));
        assert_eq!(board_label(&v.boards[0], &v), "Flock · #2/2");
        assert_eq!(board_label(&v.boards[1], &v), "Barn · …");
        assert!(refresh_hint(&v, now).contains("some boards were never loaded"));
        let mut one = v.clone();
        one.boards.truncate(1);
        let hint = refresh_hint(&one, now);
        assert!(hint.contains("updated 4 min ago") && hint.contains("next refresh in 11 min"), "{hint}");
        let mut w = LeaderboardWindow::new();
        assert!(matches!(w.request(2024), Some(Command::ViewLeaderboards(2024))));
        assert!(w.request(2024).is_none());
        assert!(w.request(2023).is_some());
    }
}
