//! The provider contract: what an event (Advent of Code, ...) must offer. **Contract (wave 0).**
//! Implemented by `adv-provider` (WP 1d).

use crate::doc::Doc;
use crate::ids::{EventId, PartRef, PuzzleId};
use crate::leaderboard::{BoardRef, Leaderboard, Memberships};
use crate::samples::SampleSet;
use chrono::{DateTime, Utc};
use std::collections::BTreeMap;
use std::time::Duration;

/// UI labels for the hierarchy levels.
#[derive(Debug, Clone)]
pub struct Labels {
    /// AoC: "Advent of Code".
    pub event: &'static str,
    /// AoC: "Year".
    pub set: &'static str,
    /// AoC: "Day".
    pub puzzle: &'static str,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PuzzleDescription {
    pub id: PuzzleId,
    pub title: String,
    /// One entry per *visible* part (part 2 appears after part 1 is solved).
    pub parts: Vec<PartDescription>,
    /// Samples extracted from the description.
    pub samples: SampleSet,
    pub fetched_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PartDescription {
    pub part: u8,
    pub doc: Doc,
    /// The accepted answer, when the page shows "Your puzzle answer was …".
    pub answer: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct SetProgress {
    pub set: u32,
    /// puzzle → stars earned (0..=parts_per_puzzle).
    pub stars: BTreeMap<u32, u8>,
    /// Logged-in user name, when the page shows it.
    pub user: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SubmitOutcome {
    Correct,
    Wrong {
        hint: Option<Hint>,
        wait: Option<Duration>,
    },
    RateLimited {
        wait: Option<Duration>,
    },
    /// Submitted for a part that's not current (already solved or locked).
    WrongLevel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hint {
    TooHigh,
    TooLow,
}

#[derive(Debug, thiserror::Error)]
pub enum ProviderError {
    #[error("not authenticated (run `adv auth login`)")]
    NotAuthenticated,
    #[error("session expired or invalid (run `adv auth login`)")]
    SessionExpired,
    #[error("puzzle not unlocked yet (unlocks {0})")]
    Locked(DateTime<Utc>),
    #[error("not found")]
    NotFound,
    #[error("network: {0}")]
    Network(String),
    #[error("unexpected page content: {0}")]
    Parse(String),
    /// The site refused the request and said why (e.g. an invalid leaderboard join code).
    #[error("{0}")]
    Rejected(String),
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
}

#[async_trait::async_trait]
pub trait Provider: Send + Sync {
    fn event(&self) -> EventId;
    fn labels(&self) -> Labels;
    fn parts_per_puzzle(&self) -> u8;
    /// Number of puzzles in a set (AoC: 25 up to 2024, 12 from 2025).
    fn puzzles_in_set(&self, set: u32) -> u32;
    /// Sets that exist (AoC: 2015..=current).
    fn sets(&self, now: DateTime<Utc>) -> Vec<u32>;
    fn unlock_time(&self, id: &PuzzleId) -> DateTime<Utc>;
    fn is_unlocked(&self, id: &PuzzleId, now: DateTime<Utc>) -> bool {
        now >= self.unlock_time(id)
    }
    /// The "current" puzzle while the event runs (AoC: today in December, Eastern time).
    fn current(&self, now: DateTime<Utc>) -> Option<PuzzleId>;
    /// Arguments identifying the puzzle to a solution (AoC: `--year Y --day D`). Informational;
    /// the runner uses `adv_protocol::Invocation`.
    fn web_url(&self, id: &PuzzleId) -> String;

    /// Description (cached; `refresh` forces a re-fetch if allowed by caching rules).
    async fn description(&self, id: &PuzzleId, refresh: bool) -> Result<PuzzleDescription, ProviderError>;
    /// Personal input (cached forever once fetched).
    async fn input(&self, id: &PuzzleId) -> Result<String, ProviderError>;
    /// Stars per puzzle in a set.
    async fn progress(&self, set: u32) -> Result<SetProgress, ProviderError>;
    /// Last progress known locally for `set` and when it was fetched. **No network, no TTL**: an
    /// old entry is still returned (front ends show it at startup, then refresh on demand).
    /// `None` = never fetched (unknown, which is different from "0 stars"). Implementations
    /// should update this cache on every successful `progress`/`refresh_progress` fetch.
    fn cached_progress(&self, set: u32) -> Option<(SetProgress, DateTime<Utc>)> {
        let _ = set;
        None
    }
    /// Whether the description of `id` has been downloaded ("read"). **No network**; cheap enough
    /// to call for every puzzle at startup (a file-existence check for AoC).
    fn has_cached_description(&self, id: &PuzzleId) -> bool {
        let _ = id;
        false
    }
    /// Like [`Provider::progress`] but always fetches (ignores cache freshness), then updates the
    /// local cache read by [`Provider::cached_progress`]. Used for manual refreshes and the daily
    /// "new challenges" check. On error the cache is left as it was.
    async fn refresh_progress(&self, set: u32) -> Result<SetProgress, ProviderError> {
        self.progress(set).await
    }
    /// Submit an answer. Callers must have obtained explicit user approval.
    async fn submit(&self, part: &PartRef, answer: &str) -> Result<SubmitOutcome, ProviderError>;

    // ---------------------------------------------------------------- private leaderboards
    //
    // Fetches are debounced by the provider: while the cached data is younger than
    // [`LEADERBOARD_MIN_AGE`](crate::leaderboard::LEADERBOARD_MIN_AGE) the cache is returned
    // and nothing is requested, so callers may call these whenever the user looks. Each returns
    // the data with the time it was fetched. Providers without leaderboards keep the defaults
    // (`NotFound` / `None`).

    /// The boards the user belongs to (account-wide, not per set) and the user's member id.
    async fn memberships(&self) -> Result<(Memberships, DateTime<Utc>), ProviderError> {
        Err(ProviderError::NotFound)
    }
    /// Last fetched [`memberships`](Provider::memberships), any age, no network.
    fn cached_memberships(&self) -> Option<(Memberships, DateTime<Utc>)> {
        None
    }
    /// One board's standings for `set`.
    async fn leaderboard(&self, set: u32, id: &str) -> Result<(Leaderboard, DateTime<Utc>), ProviderError> {
        let _ = (set, id);
        Err(ProviderError::NotFound)
    }
    /// Last fetched [`leaderboard`](Provider::leaderboard), any age, no network.
    fn cached_leaderboard(&self, set: u32, id: &str) -> Option<(Leaderboard, DateTime<Utc>)> {
        let _ = (set, id);
        None
    }
    /// Join a board with its join code; returns the board joined. Membership is re-fetched
    /// (ignoring the debounce, since it changed) so the board shows up at once.
    async fn join_leaderboard(&self, code: &str) -> Result<BoardRef, ProviderError> {
        let _ = code;
        Err(ProviderError::NotFound)
    }
    /// The site's page for a board's standings (for an "open in browser" action).
    fn leaderboard_url(&self, set: u32, id: &str) -> Option<String> {
        let _ = (set, id);
        None
    }
}
