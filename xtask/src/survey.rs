//! `cargo xtask sample-survey [--fetch YEARS] [--cache DIR] [--verbose]`
//!
//! Runs the AoC sample extractor over every cached `description.html` and prints one block per
//! day (parts present, samples per part, each sample's input preview and expected answers), then
//! totals. Measures how well `adv_provider::aoc::parse::extract_samples` does on real pages.
//!
//! * `--cache DIR` — the cache root holding `aoc/<year>/<dd>/description.html` (default: the
//!   per-user data dir's `.adv/cache`, i.e. `ADV_DATA_DIR` or the platform data dir).
//! * `--fetch YEARS` — first fetch missing day pages (`2015..2025`, `2016`, `2015,2017..2019`)
//!   through the provider's normal `description()` path: the configured session and User-Agent,
//!   the same git-ignored cache, one request at a time at least 2 s apart. Days already cached and
//!   days not yet released are skipped.
//! * `--verbose` — also print every sample input in full.

use adv_core::PuzzleId;
use adv_core::provider::{Provider, ProviderError, PuzzleDescription};
use adv_provider::aoc::{self, AocProvider, TokenFn};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Minimum seconds between network requests, whatever the config says.
const MIN_THROTTLE_SECS: f64 = 2.0;

pub fn run(args: &[String]) -> anyhow::Result<()> {
    let mut fetch: Option<Vec<u32>> = None;
    let mut cache: Option<PathBuf> = None;
    let mut verbose = false;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--fetch" => {
                let v = it.next().ok_or_else(|| anyhow::anyhow!("--fetch needs YEARS (e.g. 2015..2025)"))?;
                fetch = Some(parse_years(v)?);
            }
            "--cache" => cache = Some(PathBuf::from(it.next().ok_or_else(|| anyhow::anyhow!("--cache needs DIR"))?)),
            "--verbose" | "-v" => verbose = true,
            other => anyhow::bail!(
                "unknown argument {other}\nusage: cargo xtask sample-survey [--fetch YEARS] [--cache DIR] [--verbose]"
            ),
        }
    }
    let project = adv_core::config::Project::user()?;
    let cache = cache.unwrap_or_else(|| project.cache_dir());
    if let Some(years) = fetch {
        let mut config = project.config.aoc.clone();
        if !(config.throttle_secs.is_finite() && config.throttle_secs >= MIN_THROTTLE_SECS) {
            config.throttle_secs = MIN_THROTTLE_SECS;
        }
        fetch_missing(config, &cache, &years)?;
    }
    survey(&cache, verbose)
}

/// `2015..2025` (inclusive), `2016`, or a comma list of those.
fn parse_years(s: &str) -> anyhow::Result<Vec<u32>> {
    let mut out = vec![];
    for part in s.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        let parsed = match part.split_once("..") {
            Some((a, b)) => {
                let (a, b): (u32, u32) = (a.trim().parse()?, b.trim_start_matches('=').trim().parse()?);
                (a..=b).collect()
            }
            None => vec![part.parse()?],
        };
        out.extend(parsed);
    }
    out.sort_unstable();
    out.dedup();
    if out.is_empty() {
        anyhow::bail!("no years in {s:?}");
    }
    Ok(out)
}

fn token_fn() -> TokenFn {
    Arc::new(|| {
        use adv_auth::CredentialStore;
        adv_auth::DefaultStore::default().load("aoc").ok().flatten().map(|c| c.token)
    })
}

fn fetch_missing(config: adv_core::config::AocConfig, cache: &Path, years: &[u32]) -> anyhow::Result<()> {
    let provider = AocProvider::new(config, cache.to_path_buf(), token_fn());
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build()?;
    let now = chrono::Utc::now();
    let (mut fetched, mut failed) = (0, 0);
    for &year in years {
        for day in 1..=aoc::days_in_year(year) {
            let id = PuzzleId::aoc(year, day);
            if aoc::unlock_time(year, day) > now || provider.has_cached_description(&id) {
                continue;
            }
            eprint!("fetch {year}/{day:02} ... ");
            match rt.block_on(provider.description(&id, false)) {
                Ok(d) => {
                    fetched += 1;
                    eprintln!("ok ({} part(s))", d.parts.len());
                }
                Err(e @ (ProviderError::NotAuthenticated | ProviderError::SessionExpired)) => {
                    eprintln!("{e}");
                    anyhow::bail!("fetching needs a valid AoC session (`adv auth login`); fetched {fetched} page(s)");
                }
                Err(e) => {
                    failed += 1;
                    eprintln!("failed: {e}");
                }
            }
        }
    }
    eprintln!("fetched {fetched} page(s), {failed} failed");
    Ok(())
}

/// Every `aoc/<year>/<dd>/description.html` under `cache`, sorted by (year, day).
fn cached_pages(cache: &Path) -> Vec<(u32, u32, PathBuf)> {
    let mut out = vec![];
    let Ok(years) = std::fs::read_dir(cache.join("aoc")) else {
        return out;
    };
    for y in years.flatten() {
        let Some(year) = y.file_name().to_str().and_then(|s| s.parse::<u32>().ok()) else { continue };
        let Ok(days) = std::fs::read_dir(y.path()) else { continue };
        for d in days.flatten() {
            let Some(day) = d.file_name().to_str().and_then(|s| s.parse::<u32>().ok()) else { continue };
            let page = d.path().join("description.html");
            if page.is_file() {
                out.push((year, day, page));
            }
        }
    }
    out.sort();
    out
}

/// First 40 chars of the input with newlines escaped, plus its line count.
fn preview(input: &str) -> String {
    let lines = input.trim_end_matches('\n').lines().count();
    let mut p: String = input.trim_end_matches('\n').chars().take(40).collect();
    let cut = input.trim_end_matches('\n').chars().count() > 40;
    p = p.replace('\\', "\\\\").replace('\n', "\\n").replace('\t', "\\t");
    format!("\"{p}{}\" ({lines} line{})", if cut { "..." } else { "" }, if lines == 1 { "" } else { "s" })
}

#[derive(Default)]
struct Totals {
    days: usize,
    errors: usize,
    p1_any: usize,
    p1_expected: usize,
    p2_text: usize,
    p2_any: usize,
    p2_expected: usize,
}

fn survey(cache: &Path, verbose: bool) -> anyhow::Result<()> {
    let pages = cached_pages(cache);
    println!("sample survey of {} ({} cached day pages)", cache.join("aoc").display(), pages.len());
    let mut t = Totals::default();
    for (year, day, path) in pages {
        t.days += 1;
        let html = std::fs::read_to_string(&path)?;
        let d: PuzzleDescription = match aoc::parse::day_page(&PuzzleId::aoc(year, day), &html) {
            Ok(d) => d,
            Err(e) => {
                t.errors += 1;
                println!("{year}/{day:02}  PARSE ERROR: {e}");
                continue;
            }
        };
        let s = &d.samples;
        let p1 = s.for_part(1);
        let p2 = s.for_part(2);
        println!("{year}/{day:02}  parts={}  p1={}  p2={}  {}", d.parts.len(), p1.len(), p2.len(), d.title);
        for (i, sample) in s.samples.iter().enumerate() {
            let exp: Vec<String> = sample.expected.iter().map(|(p, e)| format!("p{p}={e:?}")).collect();
            println!("    [{i}] {}  {}", preview(&sample.input), exp.join(" "));
            if verbose {
                for line in sample.input.trim_end_matches('\n').lines() {
                    println!("        | {line}");
                }
            }
        }
        if !p1.is_empty() {
            t.p1_any += 1;
        }
        if p1.iter().any(|p| p.expected.is_some()) {
            t.p1_expected += 1;
        }
        if d.parts.len() >= 2 {
            t.p2_text += 1;
            if !p2.is_empty() {
                t.p2_any += 1;
            }
            if p2.iter().any(|p| p.expected.is_some()) {
                t.p2_expected += 1;
            }
        }
    }
    let pct = |n: usize, of: usize| if of == 0 { 0.0 } else { 100.0 * n as f64 / of as f64 };
    println!();
    println!(
        "days scanned:                         {}{}",
        t.days,
        if t.errors > 0 { format!(" ({} parse errors)", t.errors) } else { String::new() }
    );
    println!("days with a part-1 sample:            {} ({:.0}%)", t.p1_any, pct(t.p1_any, t.days));
    println!("  ... with a part-1 expected answer:  {} ({:.0}%)", t.p1_expected, pct(t.p1_expected, t.days));
    println!("days with part-2 text:                {}", t.p2_text);
    println!("  ... with a part-2 sample:           {} ({:.0}%)", t.p2_any, pct(t.p2_any, t.p2_text));
    println!("  ... with a part-2 expected answer:  {} ({:.0}%)", t.p2_expected, pct(t.p2_expected, t.p2_text));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn years() {
        assert_eq!(parse_years("2015..2017").unwrap(), vec![2015, 2016, 2017]);
        assert_eq!(parse_years("2020,2015..=2016").unwrap(), vec![2015, 2016, 2020]);
        assert!(parse_years("").is_err());
    }

    #[test]
    fn previews() {
        assert_eq!(preview("ab\ncd\n"), "\"ab\\ncd\" (2 lines)");
        assert_eq!(preview(&"x".repeat(50)), format!("\"{}...\" (1 line)", "x".repeat(40)));
    }
}
