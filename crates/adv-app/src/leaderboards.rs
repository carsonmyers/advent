//! What the engine knows about private leaderboards (`Shared::leaderboards`), and the
//! [`LeaderboardsView`] built from it for the UI. Pure: the engine fills it from the provider.

use crate::{BoardView, LeaderboardsView, ProgressStatus};
use adv_core::leaderboard::{Leaderboard, Memberships, may_refresh};
use chrono::{DateTime, Utc};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Default)]
pub(crate) struct LbModel {
    /// The boards list and when it was fetched (cache or network).
    pub memberships: Option<(Memberships, DateTime<Utc>)>,
    /// Standings per (set, board id) and when they were fetched.
    pub boards: HashMap<(u32, String), (Leaderboard, DateTime<Utc>)>,
    /// The last fetch of (set, board) failed.
    pub errors: HashMap<(u32, String), String>,
    /// Per-set status overrides (`Loading`, `Failed`); absent = Known once requested.
    pub status: HashMap<u32, ProgressStatus>,
    /// Sets whose cached standings were loaded (or looked for) already.
    pub loaded: HashSet<u32>,
    /// The user's name (from the progress pages), to find them by name.
    pub user: Option<String>,
    pub joining: bool,
}

impl LbModel {
    pub fn view(&self, set: u32) -> LeaderboardsView {
        let status = match self.status.get(&set) {
            Some(s) => s.clone(),
            None if self.loaded.contains(&set) => ProgressStatus::Known,
            None => ProgressStatus::Unknown,
        };
        let (me, boards, listed_at) = match &self.memberships {
            Some((m, at)) => (m.me.clone(), m.boards.as_slice(), Some(*at)),
            None => (None, &[][..], None),
        };
        let boards = boards
            .iter()
            .map(|b| {
                let key = (set, b.id.clone());
                let cached = self.boards.get(&key);
                BoardView {
                    board: b.clone(),
                    data: cached.map(|(d, _)| d.clone()),
                    fetched_at: cached.map(|(_, at)| *at),
                    error: self.errors.get(&key).cloned(),
                }
            })
            .collect();
        LeaderboardsView {
            set,
            status,
            listed: self.memberships.is_some(),
            me,
            user: self.user.clone(),
            boards,
            listed_at,
            joining: self.joining,
        }
    }

    /// Whether a fetch for `set` would get anything new at `now`: the list or one of its boards
    /// is missing or past the debounce window.
    pub fn due(&self, set: u32, now: DateTime<Utc>) -> bool {
        let Some((m, at)) = &self.memberships else { return true };
        may_refresh(Some(*at), now)
            || m.boards.iter().any(|b| may_refresh(self.boards.get(&(set, b.id.clone())).map(|(_, t)| *t), now))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use adv_core::leaderboard::BoardRef;

    fn board(id: &str) -> Leaderboard {
        Leaderboard { id: id.into(), set: 2024, owner_id: id.into(), members: vec![] }
    }

    #[test]
    fn due_follows_the_debounce_window() {
        let now = Utc::now();
        let mut m = LbModel::default();
        assert!(m.due(2024, now), "nothing listed yet");
        let refs = vec![BoardRef { id: "1".into(), name: "One".into() }];
        m.memberships = Some((Memberships { me: None, boards: refs }, now));
        assert!(m.due(2024, now), "board never fetched");
        m.boards.insert((2024, "1".into()), (board("1"), now - chrono::Duration::minutes(5)));
        assert!(!m.due(2024, now));
        assert!(m.due(2023, now), "other years have their own standings");
        assert!(m.due(2024, now + chrono::Duration::minutes(11)));
        let v = m.view(2024);
        assert!(v.listed && v.boards[0].data.is_some());
        assert_eq!(v.status, ProgressStatus::Unknown);
        assert_eq!(v.oldest(), Some(now - chrono::Duration::minutes(5)));
        assert_eq!(v.next_refresh(now), Some(now + chrono::Duration::minutes(10)));
        assert!(m.view(2023).boards[0].data.is_none());
        assert_eq!(m.view(2023).oldest(), None);
    }
}
