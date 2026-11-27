//! `adv progress`: stars for a year, from the provider (falls back to local state offline).

use super::style::{Tone, enabled, paint, paint_with};
use super::{Ctx, provider_hint};
use adv_core::provider::Provider;
use adv_provider::aoc::{days_in_year, latest_year};
use std::collections::BTreeMap;

/// Days per row of the table.
const PER_ROW: u32 = 5;

/// The star table (pure): rows of `day  ★★`, five days per row, plus a total line.
/// Two stars `★★`, one `★·`, none `··`.
pub fn star_table(year: u32, stars: &BTreeMap<u32, u8>, days: u32, color: bool) -> Vec<String> {
    let mut out = vec![paint_with(color, Tone::Heading, &format!("{year}"))];
    let mut row = String::new();
    for day in 1..=days {
        let n = stars.get(&day).copied().unwrap_or(0).min(2);
        let cell = match n {
            2 => paint_with(color, Tone::Star, "★★"),
            1 => format!("{}{}", paint_with(color, Tone::Star, "★"), paint_with(color, Tone::Dim, "·")),
            _ => paint_with(color, Tone::Dim, "··"),
        };
        if !row.is_empty() {
            row.push_str("   ");
        }
        row.push_str(&format!("{day:>2} {cell}"));
        if day % PER_ROW == 0 || day == days {
            out.push(format!("  {row}"));
            row.clear();
        }
    }
    let total: u32 = stars.iter().filter(|(d, _)| **d <= days).map(|(_, s)| u32::from((*s).min(2))).sum();
    out.push(format!("  {total}/{} stars", days * 2));
    out
}

/// Stars known locally (from `state.solved`).
pub fn local_stars(state: &adv_core::state::State, year: u32) -> BTreeMap<u32, u8> {
    let mut m = BTreeMap::new();
    for day in 1..=days_in_year(year) {
        let id = adv_core::PuzzleId::aoc(year, day);
        let n = (1..=2u8).filter(|p| state.is_solved(&id.part(*p))).count() as u8;
        if n > 0 {
            m.insert(day, n);
        }
    }
    m
}

pub fn run(ctx: &mut Ctx) -> anyhow::Result<()> {
    let year = ctx
        .target
        .year
        .or_else(|| ctx.state.cursor.as_ref().map(|c| c.puzzle.set))
        .unwrap_or_else(|| latest_year(chrono::Utc::now()));
    let days = days_in_year(year);
    match ctx.rt.block_on(ctx.provider.progress(year)) {
        Ok(p) => {
            if let Some(u) = &p.user {
                println!("{}", paint(Tone::Dim, &format!("logged in as {u}")));
            }
            for l in star_table(year, &p.stars, days, enabled()) {
                println!("{l}");
            }
        }
        Err(e) => {
            eprintln!(
                "{} could not load progress from adventofcode.com ({e}); showing parts solved here",
                paint(Tone::Warn, "note:")
            );
            if let Some(h) = provider_hint(&e) {
                eprintln!("{} {h}", paint(Tone::Info, "hint:"));
            }
            for l in star_table(year, &local_stars(&ctx.state, year), days, enabled()) {
                println!("{l}");
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_25_and_12() {
        let stars = BTreeMap::from([(1, 2), (2, 1), (25, 2)]);
        let t = star_table(2024, &stars, 25, false);
        assert_eq!(t[0], "2024");
        assert_eq!(t[1], "   1 ★★    2 ★·    3 ··    4 ··    5 ··");
        assert_eq!(t.len(), 1 + 5 + 1);
        assert!(t[5].ends_with("25 ★★"));
        assert_eq!(t[6], "  5/50 stars");
        let t = star_table(2025, &BTreeMap::new(), 12, false);
        assert_eq!(t.len(), 1 + 3 + 1);
        assert_eq!(t[3], "  11 ··   12 ··");
        assert_eq!(t[4], "  0/24 stars");
    }
}
