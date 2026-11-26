//! Unlock rules: pure functions of `now`.

use adv_core::PuzzleId;
use adv_core::config::AocConfig;
use adv_core::provider::Provider;
use adv_provider::aoc::{self, AocProvider};
use chrono::{DateTime, TimeZone, Utc};
use std::sync::Arc;

fn utc(y: i32, mo: u32, d: u32, h: u32, mi: u32, s: u32) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(y, mo, d, h, mi, s).unwrap()
}

fn provider() -> AocProvider {
    AocProvider::new(
        AocConfig::default(),
        std::env::temp_dir(),
        Arc::new(|| None),
    )
}

#[test]
fn days_per_year() {
    let p = provider();
    assert_eq!(p.puzzles_in_set(2015), 25);
    assert_eq!(p.puzzles_in_set(2024), 25);
    assert_eq!(p.puzzles_in_set(2025), 12);
    assert_eq!(p.puzzles_in_set(2030), 12);
}

#[test]
fn unlock_is_midnight_eastern() {
    let p = provider();
    // EST = UTC-5 in December.
    assert_eq!(
        p.unlock_time(&PuzzleId::aoc(2024, 1)),
        utc(2024, 12, 1, 5, 0, 0)
    );
    assert_eq!(
        p.unlock_time(&PuzzleId::aoc(2025, 12)),
        utc(2025, 12, 12, 5, 0, 0)
    );
    let id = PuzzleId::aoc(2024, 3);
    assert!(!p.is_unlocked(&id, utc(2024, 12, 3, 4, 59, 59)));
    assert!(p.is_unlocked(&id, utc(2024, 12, 3, 5, 0, 0)));
    assert_eq!(aoc::unlock_time(2015, 25), utc(2015, 12, 25, 5, 0, 0));
}

#[test]
fn current_puzzle_eastern_boundaries() {
    let p = provider();
    // 23:59 Nov 30 Eastern is still November.
    assert_eq!(p.current(utc(2024, 12, 1, 4, 59, 0)), None);
    assert_eq!(
        p.current(utc(2024, 12, 1, 5, 0, 0)),
        Some(PuzzleId::aoc(2024, 1))
    );
    // 03:00 UTC Dec 26 is still Dec 25 in New York.
    assert_eq!(
        p.current(utc(2024, 12, 26, 3, 0, 0)),
        Some(PuzzleId::aoc(2024, 25))
    );
    assert_eq!(p.current(utc(2024, 12, 26, 5, 0, 0)), None);
    // 2025 has 12 days.
    assert_eq!(
        p.current(utc(2025, 12, 12, 12, 0, 0)),
        Some(PuzzleId::aoc(2025, 12))
    );
    assert_eq!(p.current(utc(2025, 12, 13, 12, 0, 0)), None);
    assert_eq!(p.current(utc(2025, 7, 4, 12, 0, 0)), None);
    // Jan 1 00:30 UTC is still Dec 31 Eastern — outside the event either way.
    assert_eq!(p.current(utc(2025, 1, 1, 0, 30, 0)), None);
}

#[test]
fn sets_include_current_year_only_after_dec_1() {
    let p = provider();
    let s = p.sets(utc(2025, 12, 1, 4, 59, 59));
    assert_eq!(s.first(), Some(&2015));
    assert_eq!(s.last(), Some(&2024));
    assert_eq!(p.sets(utc(2025, 12, 1, 5, 0, 0)).last(), Some(&2025));
    assert_eq!(p.sets(utc(2026, 3, 1, 0, 0, 0)).last(), Some(&2025));
    // 2026-01-01 03:00 UTC = Dec 31 2025 Eastern.
    assert_eq!(p.sets(utc(2026, 1, 1, 3, 0, 0)).last(), Some(&2025));
    assert_eq!(p.sets(utc(2015, 12, 1, 5, 0, 0)), vec![2015]);
}
