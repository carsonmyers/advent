//! Private leaderboards: the model providers return and the ranking every front end shows.
//!
//! On Advent of Code, *membership* is per account and spans every year (you join a leaderboard
//! once), while the *scores* are per year: each year has its own standings for the same board.
//! So the list of boards ([`Memberships`]) is fetched once, and each board's [`Leaderboard`] is
//! fetched per set (year).

use chrono::{DateTime, Utc};
use std::collections::BTreeMap;
use std::time::Duration;

/// The least time between two fetches of the same leaderboard data. AoC asks tools not to request
/// private leaderboards more often than once every 15 minutes, so providers serve their cache
/// while it is younger than this, whatever the caller asks for.
pub const LEADERBOARD_MIN_AGE: Duration = Duration::from_secs(15 * 60);

/// One leaderboard the user belongs to.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct BoardRef {
    /// Provider id (AoC: the owner's user id, also the prefix of the join code).
    pub id: String,
    /// Display name as the site shows it (AoC: "Alice's private leaderboard"), or a fallback.
    pub name: String,
}

/// The leaderboards the logged-in user belongs to, and who that user is.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Memberships {
    /// The user's own member id, when the site shows it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub me: Option<String>,
    #[serde(default)]
    pub boards: Vec<BoardRef>,
}

/// One board's standings for one set (year).
#[derive(Debug, Clone, PartialEq)]
pub struct Leaderboard {
    pub id: String,
    pub set: u32,
    pub owner_id: String,
    /// Every member, in no particular order; see [`Leaderboard::standings`].
    pub members: Vec<Member>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Member {
    pub id: String,
    /// `None` for anonymous users.
    pub name: Option<String>,
    pub local_score: u64,
    pub stars: u32,
    pub last_star: Option<DateTime<Utc>>,
    /// puzzle → stars earned (only puzzles with at least one star).
    pub days: BTreeMap<u32, u8>,
}

impl Member {
    /// The name, or AoC's "(anonymous user #id)".
    pub fn display_name(&self) -> String {
        match self.name.as_deref().map(str::trim).filter(|n| !n.is_empty()) {
            Some(n) => n.to_string(),
            None => format!("(anonymous user #{})", self.id),
        }
    }
}

/// A member's place in [`Leaderboard::standings`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Standing<'a> {
    /// 1-based. Members with the same score and stars share a rank (1, 2, 2, 4).
    pub rank: usize,
    pub member: &'a Member,
}

impl Leaderboard {
    /// Members by local score (desc), then stars (desc), then who got their last star first,
    /// then id. Ties in score and stars share a rank.
    pub fn standings(&self) -> Vec<Standing<'_>> {
        let mut sorted: Vec<&Member> = self.members.iter().collect();
        sorted.sort_by(|a, b| {
            b.local_score
                .cmp(&a.local_score)
                .then(b.stars.cmp(&a.stars))
                .then_with(|| match (a.last_star, b.last_star) {
                    (Some(x), Some(y)) => x.cmp(&y),
                    (Some(_), None) => std::cmp::Ordering::Less,
                    (None, Some(_)) => std::cmp::Ordering::Greater,
                    (None, None) => std::cmp::Ordering::Equal,
                })
                .then_with(|| a.id.cmp(&b.id))
        });
        let mut out: Vec<Standing<'_>> = Vec::with_capacity(sorted.len());
        for (i, m) in sorted.into_iter().enumerate() {
            let rank = match out.last() {
                Some(prev) if prev.member.local_score == m.local_score && prev.member.stars == m.stars => prev.rank,
                _ => i + 1,
            };
            out.push(Standing { rank, member: m });
        }
        out
    }

    /// The user's member entry: by id when known, else by display name (the site's header name),
    /// only when exactly one member has it.
    pub fn find_me(&self, me: Option<&str>, user_name: Option<&str>) -> Option<&Member> {
        if let Some(id) = me
            && let Some(m) = self.members.iter().find(|m| m.id == id)
        {
            return Some(m);
        }
        let name = user_name.map(str::trim).filter(|n| !n.is_empty())?;
        let mut hits = self.members.iter().filter(|m| m.display_name() == name);
        match (hits.next(), hits.next()) {
            (Some(m), None) => Some(m),
            _ => None,
        }
    }

    /// The user's `(rank, member count)`, if they are on this board.
    pub fn position(&self, me: Option<&str>, user_name: Option<&str>) -> Option<(usize, usize)> {
        let mine = self.find_me(me, user_name)?;
        let standings = self.standings();
        let s = standings.iter().find(|s| std::ptr::eq(s.member, mine))?;
        Some((s.rank, standings.len()))
    }
}

/// "#3 of 12" (or "not on this board").
pub fn position_text(pos: Option<(usize, usize)>) -> String {
    match pos {
        Some((rank, n)) => format!("#{rank} of {n}"),
        None => "not on this board".into(),
    }
}

/// When `fetched_at` data may be fetched again ([`LEADERBOARD_MIN_AGE`] later).
pub fn next_refresh(fetched_at: DateTime<Utc>) -> DateTime<Utc> {
    fetched_at + chrono::Duration::from_std(LEADERBOARD_MIN_AGE).expect("small duration")
}

/// Whether data fetched at `fetched_at` may be fetched again at `now`.
pub fn may_refresh(fetched_at: Option<DateTime<Utc>>, now: DateTime<Utc>) -> bool {
    fetched_at.is_none_or(|t| now >= next_refresh(t))
}

/// "5 min", "1 h 20 min", "under a minute": a short duration for refresh notices.
pub fn short_duration(d: chrono::Duration) -> String {
    let mins = d.num_minutes().max(0);
    match mins {
        0 => "under a minute".into(),
        m if m < 60 => format!("{m} min"),
        m if m < 48 * 60 => match m % 60 {
            0 => format!("{} h", m / 60),
            r => format!("{} h {r} min", m / 60),
        },
        m => format!("{} days", m / (24 * 60)),
    }
}

/// [`short_duration`] rounded up to the minute, for countdowns ("next refresh in 12 min"
/// until the full 12 minutes have passed).
pub fn wait_duration(d: chrono::Duration) -> String {
    let secs = d.num_seconds().max(0);
    short_duration(chrono::Duration::seconds((secs + 59) / 60 * 60))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn m(id: &str, name: Option<&str>, score: u64, stars: u32, last: Option<i64>) -> Member {
        Member {
            id: id.into(),
            name: name.map(str::to_string),
            local_score: score,
            stars,
            last_star: last.map(|t| Utc.timestamp_opt(t, 0).unwrap()),
            days: BTreeMap::new(),
        }
    }

    fn board(members: Vec<Member>) -> Leaderboard {
        Leaderboard { id: "1".into(), set: 2024, owner_id: "1".into(), members }
    }

    #[test]
    fn standings_sort_and_share_ranks() {
        let b = board(vec![
            m("a", Some("Ann"), 10, 4, Some(200)),
            m("b", Some("Bob"), 30, 6, Some(100)),
            m("c", None, 10, 4, Some(100)),
            m("d", Some("Dee"), 0, 0, None),
            m("e", Some("Eve"), 10, 3, Some(50)),
        ]);
        let s: Vec<(usize, &str)> = b.standings().iter().map(|s| (s.rank, s.member.id.as_str())).collect();
        // c got its last star first, but shares rank 2 with a (same score and stars).
        assert_eq!(s, vec![(1, "b"), (2, "c"), (2, "a"), (4, "e"), (5, "d")]);
        assert_eq!(b.position(Some("a"), None), Some((2, 5)));
        assert_eq!(b.position(Some("zz"), Some("Eve")), Some((4, 5)));
        assert_eq!(b.position(None, Some("(anonymous user #c)")), Some((2, 5)));
        assert_eq!(b.position(None, None), None);
        assert_eq!(position_text(b.position(Some("d"), None)), "#5 of 5");
    }

    #[test]
    fn find_me_by_name_needs_a_unique_match() {
        let b = board(vec![m("a", Some("Sam"), 1, 1, None), m("b", Some("Sam"), 2, 1, None)]);
        assert!(b.find_me(None, Some("Sam")).is_none());
        assert_eq!(b.find_me(Some("b"), Some("Sam")).unwrap().id, "b");
    }

    #[test]
    fn refresh_window() {
        let t = Utc.with_ymd_and_hms(2024, 12, 1, 12, 0, 0).unwrap();
        assert!(may_refresh(None, t));
        assert!(!may_refresh(Some(t), t + chrono::Duration::minutes(14)));
        assert!(may_refresh(Some(t), t + chrono::Duration::minutes(15)));
        assert_eq!(short_duration(chrono::Duration::seconds(30)), "under a minute");
        assert_eq!(short_duration(chrono::Duration::minutes(7)), "7 min");
        assert_eq!(short_duration(chrono::Duration::minutes(80)), "1 h 20 min");
        assert_eq!(short_duration(chrono::Duration::days(3)), "3 days");
        assert_eq!(wait_duration(chrono::Duration::seconds(11 * 60 + 50)), "12 min");
        assert_eq!(wait_duration(chrono::Duration::seconds(12 * 60)), "12 min");
        assert_eq!(wait_duration(chrono::Duration::seconds(5)), "1 min");
    }
}
