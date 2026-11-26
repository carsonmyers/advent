//! # adv-tui
//!
//! The terminal UI, started by running `adv` with no verb. **Contract (wave 0); WP 3a.**
//!
//! Layout: tree pane (sets → puzzles → parts → solutions) on the left; tabs of open puzzles on the
//! right, each with Description / Output (scene + timeline bar) / Log / Runs sub-views.
//! Keys: Enter open/run samples · R run real · S submit (confirm modal) · ←/→ scrub ·
//! space play/pause · n new solution · f fetch · Tab switch pane · q quit.

use adv_core::{Project, PuzzleId};

#[derive(Debug, Clone, Default)]
pub struct TuiOptions {
    /// Puzzle to open on start (from `adv -y 2025 -d 3`).
    pub open: Option<PuzzleId>,
}

/// Run the TUI until the user quits. Restores the terminal on exit and on panic. **WP 3a.**
pub fn run(project: Project, options: TuiOptions) -> anyhow::Result<()> {
    let _ = (project, options);
    anyhow::bail!("the TUI is not implemented yet (wave 3); use a verb, e.g. `adv check` — see `adv --help`")
}
