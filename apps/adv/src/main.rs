//! `adv` — with no verb, starts the TUI; with a verb, runs the CLI (see `cli`).

mod cli;

fn main() -> anyhow::Result<()> {
    let args = cli::Cli::parse_args();
    // A release download started before `adv setup` ran: install its SDKs and templates first.
    if !matches!(args.command, Some(cli::Verb::Setup { .. }))
        && let (Ok(exe), Ok((_, data))) = (std::env::current_exe(), adv_core::config::user_dirs())
        && let Some(res) = adv_core::bundle::ensure_installed(&exe, &data)
    {
        match res {
            Ok(lines) => lines.iter().for_each(|l| eprintln!("installed {l}")),
            Err(e) => eprintln!("note: could not install the bundled SDKs and templates ({e}); run `adv setup`"),
        }
    }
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
