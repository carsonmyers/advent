//! `adv init`: create `.adv/` (config, .gitignore) and `solutions/` in the current directory.

use super::interactive;
use super::style::{Tone, paint};
use adv_core::config::{ADV_DIR, CONFIG_FILE, ConfigLevel};
use adv_core::{Project, ProjectConfig};

/// The User-Agent sent to adventofcode.com, with the user's contact appended.
pub fn user_agent_with_contact(contact: &str) -> String {
    let contact = contact.trim();
    if contact.is_empty() {
        ProjectConfig::default().aoc.user_agent
    } else {
        format!("adv/{} (+https://github.com/; contact: {contact})", env!("CARGO_PKG_VERSION"))
    }
}

/// Explain and prompt for the User-Agent contact, and save it at `level`. Returns whether it was
/// set.
pub fn ask_contact(project: &mut Project, level: ConfigLevel) -> anyhow::Result<bool> {
    println!(
        "Advent of Code asks automated tools to identify themselves, so adv adds a contact to its\n\
         User-Agent (an email address or a repository URL). It is only sent to adventofcode.com."
    );
    let contact = inquire::Text::new("Contact for the User-Agent (empty to skip):").prompt().unwrap_or_default();
    if contact.trim().is_empty() {
        return Ok(false);
    }
    project.set_value(level, "aoc.user_agent", &user_agent_with_contact(&contact))?;
    println!(
        "User-Agent: {} (saved at the {level} level, {})",
        project.config.aoc.user_agent,
        project.level_path(level).map(|p| p.display().to_string()).unwrap_or_default()
    );
    Ok(true)
}

pub fn run() -> anyhow::Result<()> {
    let cwd = std::env::current_dir()?;
    let existed = cwd.join(ADV_DIR).join(CONFIG_FILE).exists();
    let mut project = Project::init(&cwd, ProjectConfig::default())?;
    if existed {
        println!("{} already initialized at {}", paint(Tone::Dim, "note:"), project.root.display());
    } else {
        println!("{} {}", paint(Tone::Good, "created"), project.adv_dir().display());
        // The contact is personal, so it goes to the user level (shared by every project), and
        // is only asked for when no level sets one yet.
        let level = if project.layer(ConfigLevel::User).is_some() { ConfigLevel::User } else { ConfigLevel::Local };
        if project.origin("aoc.user_agent").is_none() {
            if interactive() {
                ask_contact(&mut project, level)?;
            } else {
                println!(
                    "{} run `adv config set aoc.user_agent \"adv (contact: <email or repo URL>)\" --{level}` \
                     (AoC asks tools to identify themselves).",
                    paint(Tone::Info, "hint:"),
                );
            }
        }
    }
    for root in project.solution_roots() {
        if !root.exists() {
            std::fs::create_dir_all(&root)?;
            println!("{} {}", paint(Tone::Good, "created"), root.display());
        }
    }
    println!("\nNext steps:");
    println!("  adv auth login        store your adventofcode.com session cookie");
    println!("  adv new <template>    scaffold a solution (templates live in {})", project.config.templates_dir);
    println!("  adv check             run the samples;  adv solve  runs the real input");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ua() {
        assert_eq!(user_agent_with_contact(" "), ProjectConfig::default().aoc.user_agent);
        assert!(user_agent_with_contact("me@example.com").ends_with("contact: me@example.com)"));
    }
}
