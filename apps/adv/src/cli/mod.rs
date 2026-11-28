//! CLI verbs. WP 2a owns everything under `apps/adv/src/cli/` and `apps/adv/tests/`.
//! `main.rs` only dispatches: no verb → TUI, verb → [`run`].
//!
//! Each verb lives in its own module (`check`, `solve`, `challenge`, ...). Shared plumbing lives
//! here: [`Ctx`] (runtime, project, registry, state, provider), error printing and exit codes.
//! Pure formatting lives in `render`, `output`, `list` and `progress` and is unit-tested there.

mod auth;
mod challenge;
mod check;
mod config;
mod editor;
mod fetch;
mod init;
mod leaderboard;
mod list;
mod new;
mod output;
mod progress;
mod render;
mod setup;
mod solution;
mod solve;
mod style;
mod target;

use adv_core::cursor::CursorContext;
use adv_core::provider::{Provider, ProviderError};
use adv_core::state::State;
use adv_core::{Project, Registry};
use adv_provider::aoc::{AocProvider, TokenFn};
use clap::{Args, Parser, Subcommand};
use std::io::IsTerminal;
use std::sync::Arc;
use style::{Tone, paint};

#[derive(Debug, Parser)]
#[command(name = "adv", version, about = "Puzzle-solving companion (Advent of Code). Run without a verb for the TUI.")]
pub struct Cli {
    /// Without a verb: the puzzle the TUI opens (`-y` and `-d`).
    #[command(flatten)]
    pub target: TargetArgs,
    /// Disable colored output (also: a non-empty NO_COLOR env var, or stdout not a terminal).
    #[arg(long, global = true)]
    pub no_color: bool,
    #[command(subcommand)]
    pub command: Option<Verb>,
}

impl Cli {
    /// Parse the command line; puzzle flags before a verb are an error (they go after the verbs
    /// that take them: `adv check -y 2025`).
    pub fn parse_args() -> Self {
        Self::try_parse_args(std::env::args_os()).unwrap_or_else(|e| e.exit())
    }

    pub fn try_parse_args<I, T>(args: I) -> Result<Self, clap::Error>
    where
        I: IntoIterator<Item = T>,
        T: Into<std::ffi::OsString> + Clone,
    {
        let cli = Self::try_parse_from(args)?;
        let t = &cli.target;
        let has_target =
            t.year.is_some() || t.day.is_some() || t.part.is_some() || t.solution.is_some() || t.verbose > 0;
        if cli.command.is_some() && has_target {
            use clap::CommandFactory;
            return Err(Self::command().error(
                clap::error::ErrorKind::ArgumentConflict,
                "puzzle options (-y, -d, -p, -s, -v) go after the verb that uses them, e.g. `adv check -y 2025 -d 1`",
            ));
        }
        Ok(cli)
    }
}

/// Puzzle selection of the puzzle verbs; missing values are resolved by `adv_core::cursor`.
#[derive(Debug, Clone, Args, Default)]
pub struct TargetArgs {
    /// Year (AoC) / puzzle set.
    #[arg(short = 'y', long)]
    pub year: Option<u32>,
    /// Day / puzzle number.
    #[arg(short = 'd', long)]
    pub day: Option<u32>,
    /// Part (1 or 2).
    #[arg(short = 'p', long)]
    pub part: Option<u8>,
    /// Solution name (when a puzzle has several).
    #[arg(short = 's', long)]
    pub solution: Option<String>,
    /// Increase solution verbosity (-v logs, -vv frame snapshots, -vvv all patches).
    #[arg(short = 'v', long, action = clap::ArgAction::Count)]
    pub verbose: u8,
}

#[derive(Debug, Subcommand)]
pub enum Verb {
    /// Run the sample input(s) and compare with the expected answers.
    Check {
        /// Re-run whenever the solution changes.
        #[arg(long)]
        watch: bool,
        #[command(flatten)]
        target: TargetArgs,
    },
    /// Run the real input (offers to submit an unknown answer).
    Solve {
        /// Submit without asking.
        #[arg(long)]
        submit: bool,
        #[command(flatten)]
        target: TargetArgs,
    },
    /// Show the puzzle description.
    Challenge {
        /// Only print extracted samples and expected answers.
        #[arg(long)]
        sample: bool,
        #[command(flatten)]
        target: TargetArgs,
    },
    /// Submit an answer (default: the last real-run answer).
    Submit {
        answer: Option<String>,
        /// Do not ask for confirmation.
        #[arg(long)]
        yes: bool,
        #[command(flatten)]
        target: TargetArgs,
    },
    /// List discovered solutions as a tree.
    List,
    /// Show stars for a year.
    Progress {
        /// Year (default: the current puzzle's, else the latest).
        #[arg(short = 'y', long)]
        year: Option<u32>,
    },
    /// Your position on the private leaderboards you belong to (or `join CODE`).
    ///
    /// Membership spans every year; standings are per year (-y). Data younger than 15 minutes
    /// is shown from the cache (AoC asks for at most one fetch every 15 minutes).
    #[command(visible_alias = "lb", args_conflicts_with_subcommands = true)]
    Leaderboard {
        #[command(subcommand)]
        action: Option<leaderboard::LeaderboardAction>,
        /// Only this board: its id, or part of its name (shown in full).
        board: Option<String>,
        /// Year of the standings (default: the current puzzle's, else the latest).
        #[arg(short = 'y', long)]
        year: Option<u32>,
        /// Show every member (default: the top 10, plus you).
        #[arg(long)]
        all: bool,
    },
    /// Scaffold a new solution from a template.
    New {
        /// Template (rust, go, python, typescript, ...).
        template: Option<String>,
        /// Solution name (also its folder name).
        #[arg(long)]
        name: Option<String>,
        /// Parent folder (default: the one used last, else the configured default).
        #[arg(long)]
        location: Option<std::path::PathBuf>,
        /// Year of the puzzle it solves.
        #[arg(short = 'y', long)]
        year: Option<u32>,
        /// Day of the puzzle it solves.
        #[arg(short = 'd', long)]
        day: Option<u32>,
    },
    /// Remember the solution in DIR, or every solution below it, wherever it lives.
    Add { dir: std::path::PathBuf },
    /// Download description and input ahead of time.
    Fetch {
        #[command(flatten)]
        target: TargetArgs,
    },
    /// Manage provider credentials.
    Auth {
        #[command(subcommand)]
        action: AuthAction,
    },
    /// Initialize a local adv project (`.adv/`) in the current directory.
    Init,
    /// Install the SDKs and templates that came with this download (the install scripts run it).
    Setup {
        /// The bundle folder (default: `share/` next to the adv binary).
        #[arg(long)]
        from: Option<std::path::PathBuf>,
        /// Don't add (or update) the Windows Start-menu entry.
        #[arg(long)]
        no_shortcut: bool,
    },
    /// Show or edit the configuration (local, user and system levels).
    Config {
        #[command(subcommand)]
        action: Option<config::ConfigAction>,
    },
    /// Show or edit a solution's adv.toml.
    Solution(solution::SolutionArgs),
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

/// A silent, non-zero exit (the reason was already printed).
#[derive(Debug)]
pub struct Exit(pub i32);

impl std::fmt::Display for Exit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "exit code {}", self.0)
    }
}
impl std::error::Error for Exit {}

/// Env var that makes the CLI never send a session token (no AoC request is ever made; cached
/// data still works). Used by the e2e tests; handy when working offline.
pub const OFFLINE_ENV: &str = "ADV_OFFLINE";

/// Execute a verb. Never returns an `Err` to `main`: errors are printed here (with hints) and the
/// process exits with code 1; verb-specific failures (e.g. a failing sample) exit with their own
/// code.
pub fn run(cli: Cli) -> anyhow::Result<()> {
    style::init(cli.no_color);
    let _ = tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "warn".into()))
        .with_writer(std::io::stderr)
        .try_init();
    match dispatch(cli) {
        Ok(()) => Ok(()),
        Err(e) => {
            if let Some(Exit(code)) = e.downcast_ref::<Exit>() {
                std::process::exit(*code);
            }
            print_error(&e);
            std::process::exit(1);
        }
    }
}

fn dispatch(cli: Cli) -> anyhow::Result<()> {
    let Some(verb) = cli.command else {
        anyhow::bail!("no verb given");
    };
    let load = Ctx::load;
    match verb {
        Verb::Init => init::run(),
        Verb::Setup { from, no_shortcut } => setup::run(from, !no_shortcut),
        Verb::Config { action } => config::run(action),
        Verb::Solution(args) => solution::run(args),
        Verb::Auth { action } => auth::run(action),
        Verb::Check { watch, target } => check::run(&mut load(target)?, watch),
        Verb::Solve { submit, target } => solve::run(&mut load(target)?, submit),
        Verb::Submit { answer, yes, target } => solve::submit_verb(&mut load(target)?, answer, yes),
        Verb::Challenge { sample, target } => challenge::run(&mut load(target)?, sample),
        Verb::List => list::run(&load(TargetArgs::default())?),
        Verb::Progress { year } => progress::run(&mut load(TargetArgs { year, ..Default::default() })?),
        Verb::Leaderboard { action, board, year, all } => {
            leaderboard::run(&mut load(TargetArgs { year, ..Default::default() })?, action, board, all)
        }
        Verb::New { template, name, location, year, day } => {
            let mut ctx = load(TargetArgs { year, day, ..Default::default() })?;
            new::run(&mut ctx, template, name, location).map(|_| ())
        }
        Verb::Add { dir } => add(&mut load(TargetArgs::default())?, &dir),
        Verb::Fetch { target } => fetch::run(&mut load(target)?),
    }
}

/// `adv add DIR`: remember the solutions found in `dir` (see `State::known_solutions`).
fn add(ctx: &mut Ctx, dir: &std::path::Path) -> anyhow::Result<()> {
    let dir = if dir.is_absolute() { dir.to_path_buf() } else { std::env::current_dir()?.join(dir) };
    let found = adv_core::registry::scan(&dir);
    if found.is_empty() {
        anyhow::bail!("no solutions (adv.toml) found in {}", dir.display());
    }
    for d in &found {
        let what = if ctx.state.remember_solution(d) { paint(Tone::Good, "added") } else { paint(Tone::Dim, "known") };
        println!("{what} {}", d.display());
    }
    ctx.save_state()?;
    ctx.rediscover();
    Ok(())
}

/// Print an error with its cause chain and a hint for well-known failures.
fn print_error(e: &anyhow::Error) {
    eprintln!("{} {e}", paint(Tone::Bad, "error:"));
    for cause in e.chain().skip(1) {
        eprintln!("  {} {cause}", paint(Tone::Dim, "caused by:"));
    }
    if let Some(hint) = hint_for(e) {
        eprintln!("{} {hint}", paint(Tone::Info, "hint:"));
    }
}

/// A hint for errors the user can fix with a command.
pub fn hint_for(e: &anyhow::Error) -> Option<String> {
    for cause in e.chain() {
        if let Some(p) = cause.downcast_ref::<ProviderError>() {
            return provider_hint(p);
        }
        if let Some(adv_core::config::ProjectError::NotFound(_)) = cause.downcast_ref() {
            return Some("run `adv init` in your puzzle folder to create a project".into());
        }
    }
    None
}

pub fn provider_hint(p: &ProviderError) -> Option<String> {
    match p {
        ProviderError::NotAuthenticated | ProviderError::SessionExpired => {
            Some(if std::env::var_os(OFFLINE_ENV).is_some_and(|v| !v.is_empty()) {
                format!("{OFFLINE_ENV} is set, so adv works from the cache only")
            } else {
                "run `adv auth login` to store your adventofcode.com session cookie".into()
            })
        }
        ProviderError::Locked(at) => Some(format!(
            "it unlocks at {} (your local time)",
            at.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M")
        )),
        ProviderError::Network(_) => Some("check your connection; cached data is used when available".into()),
        _ => None,
    }
}

/// Stdin and stdout are both terminals, so prompts are possible.
pub fn interactive() -> bool {
    std::io::stdin().is_terminal() && std::io::stdout().is_terminal()
}

/// Make the AoC provider for a config; the token is read from `adv_auth::DefaultStore` on every
/// request (so a re-login takes effect at once), or never when [`OFFLINE_ENV`] is set.
pub fn make_provider(config: adv_core::config::AocConfig, cache_dir: std::path::PathBuf) -> Arc<AocProvider> {
    let token: TokenFn = Arc::new(|| {
        if std::env::var_os(OFFLINE_ENV).is_some_and(|v| !v.is_empty()) {
            return None;
        }
        use adv_auth::CredentialStore;
        match adv_auth::DefaultStore::default().load("aoc") {
            Ok(c) => c.map(|c| c.token),
            Err(e) => {
                tracing::debug!(error = %e, "loading the aoc session failed");
                None
            }
        }
    });
    Arc::new(AocProvider::new(config, cache_dir, token))
}

/// Everything a puzzle verb needs.
pub struct Ctx {
    pub rt: tokio::runtime::Runtime,
    pub project: Project,
    pub registry: Registry,
    pub state: State,
    pub provider: Arc<AocProvider>,
    pub target: TargetArgs,
}

impl Ctx {
    pub fn load(target: TargetArgs) -> anyhow::Result<Self> {
        let cwd = std::env::current_dir()?;
        let project = Project::locate(&cwd)?;
        let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build()?;
        let state = State::load(&project.state_path())?;
        let registry = Registry::discover(&project.root, &project.discovery_roots(&state));
        let provider = make_provider(project.config.aoc.clone(), project.cache_dir());
        Ok(Self { rt, project, registry, state, provider, target })
    }

    pub fn cursor_ctx(&self) -> CursorContext {
        CursorContext {
            today: self.provider.current(chrono::Utc::now()),
            puzzles_in_set: adv_provider::aoc::days_in_year,
            parts_per_puzzle: 2,
        }
    }

    pub fn save_state(&self) -> anyhow::Result<()> {
        self.state.save(&self.project.state_path())?;
        Ok(())
    }

    pub fn rediscover(&mut self) {
        self.registry = Registry::discover(&self.project.root, &self.project.discovery_roots(&self.state));
    }

    /// Explicitly requested `-v` count wins over a configured verbosity when higher.
    pub fn verbosity(&self, configured: u8) -> u8 {
        configured.max(self.target.verbose).min(3)
    }
}

/// "2025 day 3 part 1"
pub fn part_label(part: &adv_core::PartRef) -> String {
    format!("{} day {} part {}", part.puzzle.set, part.puzzle.puzzle, part.part)
}

/// "2025 day 3"
pub fn puzzle_label(id: &adv_core::PuzzleId) -> String {
    format!("{} day {}", id.set, id.puzzle)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hints() {
        let e = anyhow::Error::from(ProviderError::NotAuthenticated).context("fetching input");
        assert!(hint_for(&e).is_some());
        let e = anyhow::Error::from(adv_core::config::ProjectError::NotFound(".".into()));
        assert!(hint_for(&e).unwrap().contains("adv init"));
        assert!(hint_for(&anyhow::anyhow!("x")).is_none());
    }

    #[test]
    fn cli_parses() {
        let c = Cli::try_parse_from(["adv", "check", "-y", "2015", "-d", "1", "-vv", "--no-color"]).unwrap();
        assert!(c.no_color);
        assert!(
            matches!(c.command, Some(Verb::Check { ref target, .. }) if target.year == Some(2015) && target.verbose == 2)
        );
        let c = Cli::try_parse_from(["adv", "submit", "123", "--yes"]).unwrap();
        assert!(matches!(c.command, Some(Verb::Submit { yes: true, .. })));
        // Puzzle flags only where they mean something; the top-level ones are for the TUI.
        let c = Cli::try_parse_from(["adv", "-y", "2025", "-d", "3"]).unwrap();
        assert!(c.command.is_none() && c.target.day == Some(3));
        assert!(Cli::try_parse_from(["adv", "config", "-y", "2025"]).is_err());
        assert!(Cli::try_parse_args(["adv", "-y", "2025", "config"]).is_err());
        assert!(Cli::try_parse_from(["adv", "init", "-d", "1"]).is_err());
        assert!(Cli::try_parse_from(["adv", "--no-color", "config", "--no-color"]).is_ok());
        assert!(Cli::try_parse_from(["adv", "config", "set", "aoc.throttle_secs", "4", "--user"]).is_ok());
        assert!(Cli::try_parse_from(["adv", "config", "set", "k", "v", "--user", "--local"]).is_err());
        assert!(Cli::try_parse_from(["adv", "solution", "set", "description", "x", "--dir", "a"]).is_ok());
        let c = Cli::try_parse_from(["adv", "lb", "-y", "2024", "flock", "--all"]).unwrap();
        assert!(matches!(c.command, Some(Verb::Leaderboard { action: None, ref board, year: Some(2024), all: true })
            if board.as_deref() == Some("flock")));
        let c = Cli::try_parse_from(["adv", "leaderboard", "join", "123-abc"]).unwrap();
        assert!(matches!(
            c.command,
            Some(Verb::Leaderboard { action: Some(leaderboard::LeaderboardAction::Join { .. }), .. })
        ));
    }
}
