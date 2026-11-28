//! `adv` — with no verb, starts the TUI; with a verb, runs the CLI (see `cli`).

mod cli;

use clap::Parser;

fn main() -> anyhow::Result<()> {
    let args = cli::Cli::parse();
    match args.command {
        Some(_) => cli::run(args),
        None => {
            let project = adv_core::Project::locate(&std::env::current_dir()?)?;
            let open = match (args.target.year, args.target.day) {
                (Some(y), Some(d)) => Some(adv_core::PuzzleId::aoc(y, d)),
                _ => None,
            };
            adv_tui::run(project, adv_tui::TuiOptions { open })
        }
    }
}
