//! `adv leaderboard`: your position on the private leaderboards you belong to, and
//! `adv leaderboard join CODE`.
//!
//! Membership is account-wide; standings are per year (`-y`). The provider only re-fetches data
//! older than 15 minutes (AoC's limit), so running this often is fine: it shows the cache and
//! says when it was updated.

use super::style::{Tone, enabled, paint, paint_with};
use super::{Ctx, provider_hint};
use adv_core::leaderboard::{
    BoardRef, Leaderboard, Memberships, Standing, next_refresh, position_text, short_duration, wait_duration,
};
use adv_core::provider::{Provider, ProviderError};
use adv_provider::aoc::latest_year;
use chrono::{DateTime, Utc};

/// Members shown per board without `--all` (you are always shown).
pub const TOP: usize = 10;

#[derive(Debug, clap::Subcommand)]
pub enum LeaderboardAction {
    /// Join a private leaderboard with its join code (like 123456-0a1b2c3d).
    Join { code: String },
}

/// Who "you" are on a board: your member id, else your display name.
#[derive(Debug, Clone, Default)]
pub struct Me {
    pub id: Option<String>,
    pub name: Option<String>,
}

/// "updated 3 min ago · next refresh in 12 min" (pure).
pub fn freshness(fetched_at: DateTime<Utc>, now: DateTime<Utc>) -> String {
    let ago = short_duration(now - fetched_at);
    let next = next_refresh(fetched_at);
    if next > now {
        format!("updated {ago} ago · next refresh in {}", wait_duration(next - now))
    } else {
        format!("updated {ago} ago")
    }
}

/// One board (pure): a header with your position, then the standings (`top` members, plus you
/// after a `…` when you're further down; `None` = everyone).
pub fn board_lines(
    name: &str,
    board: &Leaderboard,
    me: &Me,
    top: Option<usize>,
    fetched_at: Option<DateTime<Utc>>,
    now: DateTime<Utc>,
    color: bool,
) -> Vec<String> {
    let pos = board.position(me.id.as_deref(), me.name.as_deref());
    let mine = board.find_me(me.id.as_deref(), me.name.as_deref()).map(|m| m.id.clone());
    let mut head = format!(
        "{} {}",
        paint_with(color, Tone::Heading, name),
        paint_with(color, Tone::Dim, &format!("({}, id {})", board.set, board.id))
    );
    head.push_str(&format!("  you: {}", paint_with(color, Tone::Bold, &position_text(pos))));
    let mut out = vec![head];
    if let Some(at) = fetched_at {
        out.push(format!("  {}", paint_with(color, Tone::Dim, &freshness(at, now))));
    }
    let standings = board.standings();
    if standings.is_empty() {
        out.push(format!("  {}", paint_with(color, Tone::Dim, "no members")));
        return out;
    }
    let rank_w = standings.last().map_or(1, |s| s.rank.to_string().len());
    let score_w = standings.iter().map(|s| s.member.local_score.to_string().len()).max().unwrap_or(1);
    let star_w = standings.iter().map(|s| s.member.stars.to_string().len()).max().unwrap_or(1);
    let row = |s: &Standing<'_>| {
        let me = mine.as_deref() == Some(s.member.id.as_str());
        let text = format!(
            "{} {:>rank_w$}) {:>score_w$}  {} {:>star_w$}  {}",
            if me { "›" } else { " " },
            s.rank,
            s.member.local_score,
            paint_with(color, Tone::Star, "★"),
            s.member.stars,
            s.member.display_name(),
        );
        if me { paint_with(color, Tone::Bold, &text) } else { text }
    };
    let shown = top.unwrap_or(usize::MAX);
    for s in standings.iter().take(shown) {
        out.push(format!(" {}", row(s)));
    }
    if standings.len() > shown {
        let me_at = standings.iter().position(|s| mine.as_deref() == Some(s.member.id.as_str()));
        match me_at {
            Some(i) if i >= shown => {
                if i > shown {
                    out.push(format!("   {}", paint_with(color, Tone::Dim, "…")));
                }
                out.push(format!(" {}", row(&standings[i])));
                if i + 1 < standings.len() {
                    out.push(format!(
                        "   {}",
                        paint_with(color, Tone::Dim, &format!("… {} more", standings.len() - i - 1))
                    ));
                }
            }
            _ => out.push(format!(
                "   {}",
                paint_with(color, Tone::Dim, &format!("… {} more (--all shows everyone)", standings.len() - shown))
            )),
        }
    }
    out
}

/// Boards whose id is `filter`, or whose name contains it (case-insensitive).
pub fn pick<'a>(boards: &'a [BoardRef], filter: Option<&str>) -> Vec<&'a BoardRef> {
    let Some(f) = filter.map(str::trim).filter(|f| !f.is_empty()) else { return boards.iter().collect() };
    if let Some(b) = boards.iter().find(|b| b.id == f) {
        return vec![b];
    }
    let f = f.to_lowercase();
    boards.iter().filter(|b| b.name.to_lowercase().contains(&f)).collect()
}

fn warn(what: &str, e: &ProviderError) {
    eprintln!("{} {what}: {e}", paint(Tone::Warn, "note:"));
    if let Some(h) = provider_hint(e) {
        eprintln!("{} {h}", paint(Tone::Info, "hint:"));
    }
}

pub fn run(ctx: &mut Ctx, action: Option<LeaderboardAction>, board: Option<String>, all: bool) -> anyhow::Result<()> {
    let year = ctx
        .target
        .year
        .or_else(|| ctx.state.cursor.as_ref().map(|c| c.puzzle.set))
        .unwrap_or_else(|| latest_year(Utc::now()));
    if let Some(LeaderboardAction::Join { code }) = action {
        let b = ctx.rt.block_on(ctx.provider.join_leaderboard(&code))?;
        println!("{} {} {}", paint(Tone::Good, "joined"), b.name, paint(Tone::Dim, &format!("(id {})", b.id)));
        return show(ctx, year, Some(b.id), false);
    }
    show(ctx, year, board, all)
}

fn show(ctx: &mut Ctx, year: u32, filter: Option<String>, all: bool) -> anyhow::Result<()> {
    let provider = ctx.provider.clone();
    let memberships: Memberships = match ctx.rt.block_on(provider.memberships()) {
        Ok((m, _)) => m,
        Err(e) => match provider.cached_memberships() {
            Some((m, at)) => {
                warn("could not refresh the list of leaderboards", &e);
                eprintln!("{}", paint(Tone::Dim, &format!("  showing the list from {}", freshness(at, Utc::now()))));
                m
            }
            None => return Err(anyhow::Error::from(e).context("loading your private leaderboards")),
        },
    };
    if memberships.boards.is_empty() {
        println!("You aren't on any private leaderboard yet. Join one with `adv leaderboard join <code>`.");
        return Ok(());
    }
    let boards = pick(&memberships.boards, filter.as_deref());
    if boards.is_empty() {
        let names: Vec<String> = memberships.boards.iter().map(|b| format!("{} ({})", b.name, b.id)).collect();
        anyhow::bail!("no leaderboard matches `{}`; yours: {}", filter.unwrap_or_default(), names.join(", "));
    }
    let me = Me { id: memberships.me.clone(), name: provider.cached_progress(year).and_then(|(p, _)| p.user) };
    // One board in full when asked for by name/id; otherwise the top of each.
    let top = if all || (filter.is_some() && boards.len() == 1) { None } else { Some(TOP) };
    let mut first = true;
    for b in boards {
        let data = match ctx.rt.block_on(provider.leaderboard(year, &b.id)) {
            Ok(d) => Some(d),
            Err(e) => {
                let cached = provider.cached_leaderboard(year, &b.id);
                warn(&format!("could not refresh {}", b.name), &e);
                cached
            }
        };
        if !first {
            println!();
        }
        first = false;
        match data {
            Some((board, at)) => {
                for l in board_lines(&b.name, &board, &me, top, Some(at), Utc::now(), enabled()) {
                    println!("{l}");
                }
            }
            None => println!("{} {}", paint(Tone::Heading, &b.name), paint(Tone::Dim, "(no standings available)")),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use adv_core::leaderboard::Member;
    use chrono::TimeZone;
    use std::collections::BTreeMap;

    fn board(n: usize) -> Leaderboard {
        let members = (0..n)
            .map(|i| Member {
                id: i.to_string(),
                name: (i != 2).then(|| format!("m{i}")),
                local_score: (100 - i * 5) as u64,
                stars: (n - i) as u32,
                last_star: None,
                days: BTreeMap::new(),
            })
            .collect();
        Leaderboard { id: "42".into(), set: 2024, owner_id: "0".into(), members }
    }

    fn now() -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2024, 12, 5, 12, 0, 0).unwrap()
    }

    #[test]
    fn board_shows_top_and_you() {
        let me = Me { id: Some("13".into()), name: None };
        let at = now() - chrono::Duration::minutes(3);
        let lines = board_lines("Flock", &board(20), &me, Some(3), Some(at), now(), false);
        assert_eq!(lines[0], "Flock (2024, id 42)  you: #14 of 20");
        assert_eq!(lines[1], "  updated 3 min ago · next refresh in 12 min");
        assert_eq!(lines[2], "    1) 100  ★ 20  m0");
        assert_eq!(lines[4], "    3)  90  ★ 18  (anonymous user #2)");
        assert_eq!(lines[5], "   …");
        assert_eq!(lines[6], " › 14)  35  ★  7  m13");
        assert_eq!(lines[7], "   … 6 more");
        assert_eq!(lines.len(), 8);
    }

    #[test]
    fn board_in_full_and_when_you_are_on_top() {
        let me = Me { id: None, name: Some("m0".into()) };
        let lines = board_lines("Flock", &board(4), &me, None, None, now(), false);
        assert_eq!(lines[0], "Flock (2024, id 42)  you: #1 of 4");
        assert_eq!(lines[1], " › 1) 100  ★ 4  m0");
        assert_eq!(lines.len(), 5);
        let lines = board_lines("Flock", &board(12), &me, Some(10), None, now(), false);
        assert_eq!(lines.last().unwrap(), "   … 2 more (--all shows everyone)");
        let stranger = Me::default();
        let lines = board_lines("Flock", &board(1), &stranger, None, None, now(), false);
        assert!(lines[0].ends_with("you: not on this board"));
    }

    #[test]
    fn freshness_and_pick() {
        assert_eq!(freshness(now() - chrono::Duration::minutes(40), now()), "updated 40 min ago");
        let boards = vec![
            BoardRef { id: "1".into(), name: "Flock of Coders".into() },
            BoardRef { id: "2".into(), name: "Barn Owls".into() },
        ];
        assert_eq!(pick(&boards, None).len(), 2);
        assert_eq!(pick(&boards, Some("2"))[0].name, "Barn Owls");
        assert_eq!(pick(&boards, Some("flock"))[0].id, "1");
        assert!(pick(&boards, Some("geese")).is_empty());
    }
}
