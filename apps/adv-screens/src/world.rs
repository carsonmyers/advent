//! The demo world the screenshots show: an invented Advent of Code-like year (no real puzzle
//! text: AoC's is copyrighted), a provider that serves it from memory, a temp project with a few
//! solutions, and private leaderboards with invented members.

use crate::maze;
use adv_app::{AppCore, AppOptions, Services};
use adv_auth::{AuthError, Credential, CredentialSource, CredentialStore, SaveTarget, TokenValidator};
use adv_core::doc::{Block, Doc, Inline};
use adv_core::leaderboard::{BoardRef, Leaderboard, Member, Memberships};
use adv_core::provider::*;
use adv_core::samples::{Sample, SampleSet, SampleSource};
use adv_core::{EventId, PartRef, Project, ProjectConfig, PuzzleId};
use chrono::{DateTime, Duration, TimeZone, Utc};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub const YEAR: u32 = 2025;
/// The puzzle being worked on ("today").
pub const TODAY: u32 = 6;
/// The user's member id on the leaderboards.
const ME: &str = "1001";

/// Invented titles, one per day.
const TITLES: [&str; 12] = [
    "Sleigh Ledger",
    "Cocoa Ratios",
    "Tinsel Wiring",
    "Chimney Survey",
    "Snowglobe Sort",
    "Lantern Maze",
    "Frost Gears",
    "Reindeer Relay",
    "Ribbon Folding",
    "Bell Tower",
    "Workshop Queue",
    "Starlight Signal",
];

pub fn sample_maze() -> String {
    maze::generate(15, 9, 7, 3, 4)
}

pub fn real_maze() -> String {
    maze::generate(61, 37, 2025, 60, 40)
}

fn text(s: &str) -> Inline {
    Inline::Text { text: s.into() }
}

fn para(inlines: Vec<Inline>) -> Block {
    Block::Para { inlines }
}

fn description(id: &PuzzleId) -> PuzzleDescription {
    let title = TITLES[(id.puzzle as usize - 1) % TITLES.len()];
    let heading = Block::Heading { level: 2, inlines: vec![text(&format!("--- Day {}: {title} ---", id.puzzle))] };
    if id.puzzle != TODAY {
        let doc =
            Doc { blocks: vec![heading, para(vec![text("(The demo shows only one puzzle in full: see day 6.)")])] };
        let parts = (1..=2).map(|part| PartDescription { part, doc: doc.clone(), answer: Some("42".into()) }).collect();
        return PuzzleDescription {
            id: id.clone(),
            title: title.into(),
            parts,
            samples: SampleSet::default(),
            fetched_at: Utc::now(),
        };
    }
    let sample = sample_maze();
    let (steps, lit) = maze::answers(&sample);
    let doc = Doc {
        blocks: vec![
            heading,
            para(vec![
                text("The Elves have strung "),
                Inline::Em { text: "lanterns".into() },
                text(
                    " through the hedge maze behind the workshop. The night shift needs the quickest way from the gate (",
                ),
                Inline::Code { text: "S".into() },
                text(") to the exit ("),
                Inline::Code { text: "E".into() },
                text(")."),
            ]),
            para(vec![
                text("Hedges ("),
                Inline::Code { text: "#".into() },
                text(") can't be crossed; each step goes up, down, left or right. For example:"),
            ]),
            Block::Code { text: sample },
            para(vec![
                text("Here, the shortest route from "),
                Inline::Code { text: "S".into() },
                text(" to "),
                Inline::Code { text: "E".into() },
                text(" takes "),
                Inline::CodeEm { text: steps.to_string() },
                text(" steps."),
            ]),
            para(vec![Inline::Em { text: "How many steps does the shortest route through your maze take?".into() }]),
        ],
    };
    PuzzleDescription {
        id: id.clone(),
        title: title.into(),
        parts: vec![PartDescription { part: 1, doc, answer: None }],
        samples: SampleSet {
            samples: vec![
                Sample::new(sample_maze(), SampleSource::Extracted)
                    .with(1, steps.to_string())
                    .with(2, lit.to_string()),
            ],
            hidden: vec![],
        },
        fetched_at: Utc::now(),
    }
}

/// Serves the demo year from memory. Days up to [`TODAY`] are unlocked.
pub struct DemoProvider {
    cache_dir: PathBuf,
}

fn unlock(day: u32) -> DateTime<Utc> {
    if day <= TODAY {
        Utc.with_ymd_and_hms(2000, 1, 1, 0, 0, 0).unwrap()
    } else {
        Utc.with_ymd_and_hms(2100, 1, 1, 0, 0, 0).unwrap()
    }
}

fn stars(set: u32) -> BTreeMap<u32, u8> {
    match set {
        YEAR => (1..TODAY).map(|d| (d, 2)).collect(),
        2024 => (1..=25)
            .map(|d| {
                (
                    d,
                    if d < 19 {
                        2
                    } else if d < 23 {
                        1
                    } else {
                        0
                    },
                )
            })
            .collect(),
        _ => (1..=25).map(|d| (d, if d < 9 { 2 } else { 0 })).collect(),
    }
}

fn board(set: u32, id: &str) -> Leaderboard {
    let people: &[(&str, &str, u64, u32)] = if id == "77" {
        &[
            ("4", "Avery Chen", 182, 10),
            (ME, "Robin", 176, 10),
            ("12", "Mateo", 121, 8),
            ("9", "Hana", 90, 6),
            ("15", "Lucas", 34, 3),
        ]
    } else {
        &[
            ("2", "Jordan Patel", 268, 10),
            ("3", "Priya N.", 251, 10),
            (ME, "Robin", 244, 10),
            ("4", "Avery Chen", 239, 10),
            ("5", "Kai Müller", 201, 9),
            ("6", "", 188, 9),
            ("7", "Noor", 160, 8),
            ("8", "Elif", 144, 8),
            ("9", "Hana", 131, 7),
            ("10", "Tomasz", 99, 6),
            ("11", "Sofia", 72, 4),
            ("12", "Mateo", 51, 4),
            ("13", "Ines", 20, 2),
            ("14", "Lucas", 0, 0),
        ]
    };
    let members = people
        .iter()
        .map(|&(id, name, score, stars)| Member {
            id: id.into(),
            name: (!name.is_empty()).then(|| name.into()),
            local_score: score,
            stars,
            last_star: (stars > 0).then(|| Utc::now() - Duration::hours(score as i64 % 17)),
            days: BTreeMap::new(),
        })
        .collect();
    Leaderboard { id: id.into(), set, owner_id: id.into(), members }
}

fn memberships() -> Memberships {
    Memberships {
        me: Some(ME.into()),
        boards: vec![
            BoardRef { id: "31337".into(), name: "Platform Guild".into() },
            BoardRef { id: "77".into(), name: "Coffee Club".into() },
        ],
    }
}

#[async_trait::async_trait]
impl Provider for DemoProvider {
    fn event(&self) -> EventId {
        EventId::aoc()
    }
    fn labels(&self) -> Labels {
        Labels { event: "Advent of Code", set: "Year", puzzle: "Day" }
    }
    fn parts_per_puzzle(&self) -> u8 {
        2
    }
    fn puzzles_in_set(&self, set: u32) -> u32 {
        if set >= 2025 { 12 } else { 25 }
    }
    fn sets(&self, _now: DateTime<Utc>) -> Vec<u32> {
        vec![YEAR, 2024, 2023]
    }
    fn unlock_time(&self, id: &PuzzleId) -> DateTime<Utc> {
        if id.set == YEAR { unlock(id.puzzle) } else { unlock(1) }
    }
    fn current(&self, _now: DateTime<Utc>) -> Option<PuzzleId> {
        Some(PuzzleId::aoc(YEAR, TODAY))
    }
    fn web_url(&self, id: &PuzzleId) -> String {
        format!("https://adventofcode.com/{}/day/{}", id.set, id.puzzle)
    }
    async fn description(&self, id: &PuzzleId, _refresh: bool) -> Result<PuzzleDescription, ProviderError> {
        Ok(description(id))
    }
    async fn input(&self, id: &PuzzleId) -> Result<String, ProviderError> {
        let dir = self.cache_dir.join("aoc").join(id.set.to_string()).join(format!("{:02}", id.puzzle));
        std::fs::create_dir_all(&dir)?;
        let maze = real_maze();
        std::fs::write(dir.join("input.txt"), &maze)?;
        Ok(maze)
    }
    async fn progress(&self, set: u32) -> Result<SetProgress, ProviderError> {
        Ok(SetProgress { set, stars: stars(set), user: Some("Robin".into()) })
    }
    fn cached_progress(&self, set: u32) -> Option<(SetProgress, DateTime<Utc>)> {
        Some((SetProgress { set, stars: stars(set), user: Some("Robin".into()) }, Utc::now() - Duration::minutes(4)))
    }
    fn has_cached_description(&self, id: &PuzzleId) -> bool {
        id.set != YEAR || id.puzzle <= TODAY
    }
    async fn submit(&self, _part: &PartRef, _answer: &str) -> Result<SubmitOutcome, ProviderError> {
        Ok(SubmitOutcome::Correct)
    }
    async fn memberships(&self) -> Result<(Memberships, DateTime<Utc>), ProviderError> {
        Ok((memberships(), Utc::now() - Duration::minutes(3)))
    }
    fn cached_memberships(&self) -> Option<(Memberships, DateTime<Utc>)> {
        Some((memberships(), Utc::now() - Duration::minutes(3)))
    }
    async fn leaderboard(&self, set: u32, id: &str) -> Result<(Leaderboard, DateTime<Utc>), ProviderError> {
        Ok((board(set, id), Utc::now() - Duration::minutes(3)))
    }
    fn cached_leaderboard(&self, set: u32, id: &str) -> Option<(Leaderboard, DateTime<Utc>)> {
        Some((board(set, id), Utc::now() - Duration::minutes(3)))
    }
    fn leaderboard_url(&self, set: u32, id: &str) -> Option<String> {
        Some(format!("https://adventofcode.com/{set}/leaderboard/private/view/{id}"))
    }
}

/// Always logged in.
struct Store;

impl CredentialStore for Store {
    fn load(&self, _service: &str) -> Result<Option<Credential>, AuthError> {
        Ok(Some(Credential { token: "demo".into(), source: CredentialSource::Keyring }))
    }
    fn save(&self, _service: &str, _token: &str, _target: &SaveTarget) -> Result<CredentialSource, AuthError> {
        Ok(CredentialSource::Keyring)
    }
    fn clear(&self, _service: &str) -> Result<(), AuthError> {
        Ok(())
    }
}

struct Validator;

#[async_trait::async_trait]
impl TokenValidator for Validator {
    async fn validate(&self, _token: &str) -> Result<Option<String>, AuthError> {
        Ok(Some("Robin".into()))
    }
}

/// The demo solutions: (day, name, language). Day 6 is the real one; the others are listed only.
const SOLUTIONS: &[(u32, &str, &str)] = &[
    (1, "ledger", "python"),
    (2, "ratios", "go"),
    (3, "wiring", "rust"),
    (4, "survey", "typescript"),
    (5, "sort", "python"),
    (6, "maze-bfs", "rust"),
];

/// A temp project with the demo solutions, all run by `demo_exe`.
pub fn project(dir: &Path, demo_exe: &Path) -> anyhow::Result<Project> {
    // Visualize real runs too (the default real verbosity is 1: answer and logs only).
    let config = ProjectConfig { real_verbosity: 2, ..ProjectConfig::default() };
    let project = Project::init_with(dir, config, &adv_core::config::ConfigSources::none())?;
    let exe = demo_exe.to_string_lossy().replace('\\', "/");
    for (day, name, lang) in SOLUTIONS {
        let sol = project.root.join("solutions").join(format!("{YEAR}")).join(format!("day{day:02}")).join(name);
        std::fs::create_dir_all(&sol)?;
        std::fs::write(
            sol.join("adv.toml"),
            format!(
                "name = \"{name}\"\nlanguage = \"{lang}\"\n[run]\ncommand = ['{exe}']\n\
                 [[solves]]\nyear = {YEAR}\nday = {day}\nparts = [1, 2]\n"
            ),
        )?;
    }
    Ok(project)
}

/// The engine over the demo world.
pub fn start(project: &Project) -> anyhow::Result<AppCore> {
    let mut kinds = adv_viz::KindRegistry::builtin();
    adv_viz_custom::register_kinds(&mut kinds);
    let services = Services {
        provider: Arc::new(DemoProvider { cache_dir: project.cache_dir() }),
        validator: Arc::new(Validator),
        store: Arc::new(Store),
    };
    AppCore::start_with_services(
        project.clone(),
        AppOptions { waker: None, kinds: Some(kinds), offline: false },
        services,
    )
}
