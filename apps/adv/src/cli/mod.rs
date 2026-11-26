//! CLI verbs. **Skeleton (wave 0); WP 2a owns everything under `apps/adv/src/cli/` and
//! `apps/adv/tests/`.** `main.rs` only dispatches: no verb → TUI, verb → [`run`].

use clap::{Args, Parser, Subcommand};

#[derive(Debug, Parser)]
#[command(name = "adv", version, about = "Puzzle-solving companion (Advent of Code). Run without a verb for the TUI.")]
pub struct Cli {
    #[command(flatten)]
    pub target: TargetArgs,
    #[command(subcommand)]
    pub command: Option<Verb>,
}

/// Puzzle selection shared by all verbs; missing values are resolved by `adv_core::cursor`.
#[derive(Debug, Clone, Args, Default)]
pub struct TargetArgs {
    /// Year (AoC) / puzzle set.
    #[arg(short = 'y', long, global = true)]
    pub year: Option<u32>,
    /// Day / puzzle number.
    #[arg(short = 'd', long, global = true)]
    pub day: Option<u32>,
    /// Part (1 or 2).
    #[arg(short = 'p', long, global = true)]
    pub part: Option<u8>,
    /// Solution name (when a puzzle has several).
    #[arg(short = 's', long, global = true)]
    pub solution: Option<String>,
    /// Increase solution verbosity (-v logs, -vv frame snapshots, -vvv all patches).
    #[arg(short = 'v', long, action = clap::ArgAction::Count, global = true)]
    pub verbose: u8,
}

#[derive(Debug, Subcommand)]
pub enum Verb {
    /// Run the sample input(s) and compare with the expected answers.
    Check {
        /// Re-run whenever the solution changes.
        #[arg(long)]
        watch: bool,
    },
    /// Run the real input (offers to submit an unknown answer).
    Solve {
        /// Submit without asking.
        #[arg(long)]
        submit: bool,
    },
    /// Show the puzzle description.
    Challenge {
        /// Only print extracted samples and expected answers.
        #[arg(long)]
        sample: bool,
    },
    /// Submit an answer (default: the last real-run answer).
    Submit { answer: Option<String> },
    /// List discovered solutions as a tree.
    List,
    /// Show stars for a year.
    Progress,
    /// Scaffold a new solution from a template.
    New {
        /// Template (rust, go, python, typescript, ...).
        template: Option<String>,
        /// Solution name.
        #[arg(long)]
        name: Option<String>,
    },
    /// Download description and input ahead of time.
    Fetch,
    /// Manage provider credentials.
    Auth {
        #[command(subcommand)]
        action: AuthAction,
    },
    /// Initialize an adv project in the current directory.
    Init,
}

#[derive(Debug, Subcommand)]
pub enum AuthAction {
    /// Log in (paste the session cookie, or --browser for an embedded login window).
    Login {
        #[arg(long)]
        browser: bool,
        /// Save to a token file instead of the OS keyring.
        #[arg(long)]
        file: Option<Option<std::path::PathBuf>>,
    },
    Status,
    Logout,
}

/// Execute a verb. **WP 2a.**
pub fn run(cli: Cli) -> anyhow::Result<()> {
    let _ = cli;
    anyhow::bail!("not implemented yet (WP 2a)")
}
