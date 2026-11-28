//! HTTP client tests against httpmock (never the real site).

use adv_core::PuzzleId;
use adv_core::config::AocConfig;
use adv_core::provider::{Provider, ProviderError, SubmitOutcome};
use adv_core::samples::SampleSet;
use adv_provider::aoc::{AocProvider, STALE_MARKER};
use httpmock::prelude::*;
use std::sync::Arc;
use std::time::{Duration, Instant};

const DAY_BOTH: &str = include_str!("fixtures/day_both.html");
const DAY_PART1: &str = include_str!("fixtures/day_part1.html");
const LOGGED_OUT: &str = include_str!("fixtures/day_logged_out.html");
const CALENDAR: &str = include_str!("fixtures/calendar.html");

const UA: &str = "adv-test/1.0 (+test@example.invalid)";

fn provider(server: &MockServer, cache: &std::path::Path, throttle: f64, token: Option<&str>) -> AocProvider {
    let config = AocConfig { user_agent: UA.into(), throttle_secs: throttle, base_url: server.base_url() };
    let token = token.map(str::to_string);
    AocProvider::new(config, cache.to_path_buf(), Arc::new(move || token.clone()))
}

#[tokio::test]
async fn input_sends_cookie_and_ua_and_is_cached() {
    let server = MockServer::start_async().await;
    let m = server
        .mock_async(|when, then| {
            when.method(GET).path("/2015/day/1/input").header("cookie", "session=tok123").header("user-agent", UA);
            then.status(200).body("1\n2\n3\n");
        })
        .await;
    let dir = tempfile::tempdir().unwrap();
    let p = provider(&server, dir.path(), 0.0, Some("tok123"));
    let id = PuzzleId::aoc(2015, 1);
    assert_eq!(p.input(&id).await.unwrap(), "1\n2\n3\n");
    assert_eq!(p.input(&id).await.unwrap(), "1\n2\n3\n");
    m.assert_calls_async(1).await;
    let cached = dir.path().join("aoc").join("2015").join("01").join("input.txt");
    assert_eq!(std::fs::read_to_string(cached).unwrap(), "1\n2\n3\n");
}

#[tokio::test]
async fn input_400_is_session_expired_and_404_not_found() {
    let server = MockServer::start_async().await;
    let m400 = server
        .mock_async(|when, then| {
            when.method(GET).path("/2015/day/1/input");
            then.status(400).body("Puzzle inputs differ by user.  Please log in to get your puzzle input.\n");
        })
        .await;
    let m404 = server
        .mock_async(|when, then| {
            when.method(GET).path("/2015/day/2/input");
            then.status(404).body("404 Not Found");
        })
        .await;
    let dir = tempfile::tempdir().unwrap();
    let p = provider(&server, dir.path(), 0.0, Some("stale"));
    assert!(matches!(p.input(&PuzzleId::aoc(2015, 1)).await, Err(ProviderError::SessionExpired)));
    assert!(matches!(p.input(&PuzzleId::aoc(2015, 2)).await, Err(ProviderError::NotFound)));
    m400.assert_calls_async(1).await;
    m404.assert_calls_async(1).await;
    // Errors are not cached.
    assert!(!dir.path().join("aoc/2015/01/input.txt").exists());
}

#[tokio::test]
async fn no_token_is_not_authenticated_without_request() {
    let server = MockServer::start_async().await;
    let m = server
        .mock_async(|when, then| {
            when.any_request();
            then.status(200).body("x");
        })
        .await;
    let dir = tempfile::tempdir().unwrap();
    let p = provider(&server, dir.path(), 0.0, None);
    assert!(matches!(p.input(&PuzzleId::aoc(2015, 1)).await, Err(ProviderError::NotAuthenticated)));
    let p = provider(&server, dir.path(), 0.0, Some("   "));
    assert!(matches!(p.description(&PuzzleId::aoc(2015, 1), false).await, Err(ProviderError::NotAuthenticated)));
    m.assert_calls_async(0).await;
}

#[tokio::test]
async fn locked_and_nonexistent_puzzles_never_hit_the_server() {
    let server = MockServer::start_async().await;
    let m = server
        .mock_async(|when, then| {
            when.any_request();
            then.status(200).body(DAY_BOTH);
        })
        .await;
    let dir = tempfile::tempdir().unwrap();
    let p = provider(&server, dir.path(), 0.0, Some("tok"));
    let locked = PuzzleId::aoc(2099, 1);
    let unlock = p.unlock_time(&locked);
    assert!(matches!(p.input(&locked).await, Err(ProviderError::Locked(t)) if t == unlock));
    assert!(matches!(p.description(&locked, true).await, Err(ProviderError::Locked(_))));
    assert!(matches!(p.submit(&locked.part(1), "1").await, Err(ProviderError::Locked(_))));
    assert!(matches!(p.progress(2099).await, Err(ProviderError::Locked(_))));
    // Day 13 of a 12-day year and pre-2015 years don't exist.
    assert!(matches!(p.input(&PuzzleId::aoc(2025, 13)).await, Err(ProviderError::NotFound)));
    assert!(matches!(p.input(&PuzzleId::aoc(2014, 1)).await, Err(ProviderError::NotFound)));
    m.assert_calls_async(0).await;
}

#[tokio::test]
async fn description_cache_and_refresh_rules() {
    let server = MockServer::start_async().await;
    let m1 = server
        .mock_async(|when, then| {
            when.method(GET).path("/2015/day/1").header("cookie", "session=tok");
            then.status(200).body(DAY_BOTH);
        })
        .await;
    let m2 = server
        .mock_async(|when, then| {
            when.method(GET).path("/2015/day/2");
            then.status(200).body(DAY_PART1);
        })
        .await;
    let dir = tempfile::tempdir().unwrap();
    let p = provider(&server, dir.path(), 0.0, Some("tok"));

    // Complete page: cached, and even refresh doesn't re-fetch.
    let id1 = PuzzleId::aoc(2015, 1);
    let d = p.description(&id1, false).await.unwrap();
    assert_eq!(d.title, "Counting Sheep");
    // Links are absolutized against the configured base URL.
    let links = format!("{:?}", d.parts[0].doc);
    assert!(links.contains(&format!("{}/2015/about", server.base_url())), "{links}");
    p.description(&id1, false).await.unwrap();
    p.description(&id1, true).await.unwrap();
    m1.assert_calls_async(1).await;

    // samples.toml written next to the description.
    let day_dir = dir.path().join("aoc/2015/01");
    assert!(day_dir.join("description.html").exists());
    let samples: SampleSet = toml::from_str(&std::fs::read_to_string(day_dir.join("samples.toml")).unwrap()).unwrap();
    assert_eq!(samples, d.samples);
    assert_eq!(samples.samples[0].input, "pen A: 3 < 5\npen B: sheep & goats\npen C: 7 -> 2\n");

    // Incomplete page (part 1 only): cached without refresh, re-fetched with refresh.
    let id2 = PuzzleId::aoc(2015, 2);
    p.description(&id2, false).await.unwrap();
    p.description(&id2, false).await.unwrap();
    m2.assert_calls_async(1).await;
    p.description(&id2, true).await.unwrap();
    m2.assert_calls_async(2).await;
}

#[tokio::test]
async fn logged_out_description_is_session_expired_and_not_cached() {
    let server = MockServer::start_async().await;
    server
        .mock_async(|when, then| {
            when.method(GET).path("/2015/day/1");
            then.status(200).body(LOGGED_OUT);
        })
        .await;
    let dir = tempfile::tempdir().unwrap();
    let p = provider(&server, dir.path(), 0.0, Some("expired"));
    assert!(matches!(p.description(&PuzzleId::aoc(2015, 1), false).await, Err(ProviderError::SessionExpired)));
    assert!(!dir.path().join("aoc/2015/01/description.html").exists());
}

#[tokio::test]
async fn redirect_to_login_is_session_expired() {
    let server = MockServer::start_async().await;
    let login = server
        .mock_async(|when, then| {
            when.path("/auth/login");
            then.status(200).body("<html>please log in</html>");
        })
        .await;
    server
        .mock_async(|when, then| {
            when.method(GET).path("/2015");
            then.status(302).header("location", "/auth/login");
        })
        .await;
    let dir = tempfile::tempdir().unwrap();
    let p = provider(&server, dir.path(), 0.0, Some("tok"));
    assert!(matches!(p.progress(2015).await, Err(ProviderError::SessionExpired)));
    login.assert_calls_async(0).await;
}

#[tokio::test]
async fn progress_parses_calendar_and_caches_it() {
    let server = MockServer::start_async().await;
    let m = server
        .mock_async(|when, then| {
            when.method(GET).path("/2015");
            then.status(200).body(CALENDAR);
        })
        .await;
    let dir = tempfile::tempdir().unwrap();
    let p = provider(&server, dir.path(), 0.0, Some("tok"));
    let prog = p.progress(2015).await.unwrap();
    assert_eq!(prog.user.as_deref(), Some("Test Shepherd"));
    assert_eq!(prog.stars.get(&1), Some(&2));
    p.progress(2015).await.unwrap();
    m.assert_calls_async(1).await;
    assert!(dir.path().join("aoc/2015/calendar.html").exists());
}

#[tokio::test]
async fn submit_posts_form_and_invalidates_caches_on_correct() {
    let server = MockServer::start_async().await;
    let page = server
        .mock_async(|when, then| {
            when.method(GET).path("/2015/day/2");
            then.status(200).body(DAY_PART1);
        })
        .await;
    let cal = server
        .mock_async(|when, then| {
            when.method(GET).path("/2015");
            then.status(200).body(CALENDAR);
        })
        .await;
    let post = server
        .mock_async(|when, then| {
            when.method(POST)
                .path("/2015/day/2/answer")
                .header("cookie", "session=tok")
                .header("user-agent", UA)
                .header("content-type", "application/x-www-form-urlencoded")
                .body("level=1&answer=a+b%2Fc%26d");
            then.status(200).body(
                "<html><body><header><div class=\"user\">Test Shepherd</div></header><main><article><p>That's the right answer!  You are one gold star closer.</p></article></main></body></html>",
            );
        })
        .await;
    let dir = tempfile::tempdir().unwrap();
    let p = provider(&server, dir.path(), 0.0, Some("tok"));
    let id = PuzzleId::aoc(2015, 2);
    p.description(&id, false).await.unwrap();
    p.progress(2015).await.unwrap();
    assert!(dir.path().join("aoc/2015/calendar.html").exists());

    let out = p.submit(&id.part(1), " a b/c&d \n").await.unwrap();
    assert_eq!(out, SubmitOutcome::Correct);
    post.assert_calls_async(1).await;
    assert!(!dir.path().join("aoc/2015/calendar.html").exists());
    assert!(dir.path().join("aoc/2015/02").join(STALE_MARKER).exists());

    // Stale description is re-fetched even without refresh; calendar too.
    p.description(&id, false).await.unwrap();
    page.assert_calls_async(2).await;
    assert!(!dir.path().join("aoc/2015/02").join(STALE_MARKER).exists());
    p.progress(2015).await.unwrap();
    cal.assert_calls_async(2).await;
}

#[tokio::test]
async fn submit_wrong_keeps_caches_and_logged_out_garbage_is_expired() {
    let server = MockServer::start_async().await;
    server
        .mock_async(|when, then| {
            when.method(POST).path("/2015/day/1/answer").body("level=2&answer=7");
            then.status(200).body("<html><body><header><div class=\"user\">u</div></header><main><article><p>That's not the right answer; your answer is too low.</p></article></main></body></html>");
        })
        .await;
    server
        .mock_async(|when, then| {
            when.method(POST).path("/2015/day/3/answer");
            then.status(200).body(LOGGED_OUT);
        })
        .await;
    let dir = tempfile::tempdir().unwrap();
    let p = provider(&server, dir.path(), 0.0, Some("tok"));
    let out = p.submit(&PuzzleId::aoc(2015, 1).part(2), "7").await.unwrap();
    assert!(matches!(out, SubmitOutcome::Wrong { hint: Some(_), .. }));
    assert!(!dir.path().join("aoc/2015/01").join(STALE_MARKER).exists());
    assert!(matches!(p.submit(&PuzzleId::aoc(2015, 3).part(1), "1").await, Err(ProviderError::SessionExpired)));
}

#[tokio::test]
async fn throttle_spaces_requests() {
    let server = MockServer::start_async().await;
    server
        .mock_async(|when, then| {
            when.method(GET).path_includes("/input");
            then.status(200).body("x\n");
        })
        .await;
    let dir = tempfile::tempdir().unwrap();
    let p = provider(&server, dir.path(), 0.15, Some("tok"));
    let start = Instant::now();
    for day in 1..=3 {
        p.input(&PuzzleId::aoc(2015, day)).await.unwrap();
    }
    let elapsed = start.elapsed();
    // Three requests → at least two full intervals between them.
    assert!(elapsed >= Duration::from_millis(300), "elapsed {elapsed:?}");

    // The throttle is global: a second provider instance for the same base URL shares it.
    let p2 = provider(&server, dir.path(), 0.15, Some("tok"));
    let t = Instant::now();
    p2.input(&PuzzleId::aoc(2015, 4)).await.unwrap();
    assert!(t.elapsed() >= Duration::from_millis(100), "elapsed {:?}", t.elapsed());
}

#[tokio::test]
async fn validate_token_uses_given_token() {
    let server = MockServer::start_async().await;
    let good = server
        .mock_async(|when, then| {
            when.method(GET).path_matches(r"^/\d{4}$").header("cookie", "session=good");
            then.status(200).body(CALENDAR);
        })
        .await;
    server
        .mock_async(|when, then| {
            when.method(GET).path_matches(r"^/\d{4}$").header("cookie", "session=bad");
            then.status(200).body(LOGGED_OUT);
        })
        .await;
    let dir = tempfile::tempdir().unwrap();
    // The TokenFn holds nothing: validate_token must use its argument.
    let p = provider(&server, dir.path(), 0.0, None);
    assert_eq!(p.validate_token("good").await.unwrap().as_deref(), Some("Test Shepherd"));
    assert!(matches!(p.validate_token("bad").await, Err(ProviderError::SessionExpired)));
    assert!(matches!(p.validate_token("").await, Err(ProviderError::NotAuthenticated)));
    good.assert_calls_async(1).await;
}

#[tokio::test]
async fn cached_progress_has_no_ttl_and_refresh_always_fetches() {
    let server = MockServer::start_async().await;
    let m = server
        .mock_async(|when, then| {
            when.method(GET).path("/2015");
            then.status(200).body(CALENDAR);
        })
        .await;
    let dir = tempfile::tempdir().unwrap();
    let p = provider(&server, dir.path(), 0.0, Some("tok"));
    // Nothing cached: unknown, and no request.
    assert!(p.cached_progress(2015).is_none());
    m.assert_calls_async(0).await;

    let before = chrono::Utc::now();
    let fresh = p.refresh_progress(2015).await.unwrap();
    let (cached, at) = p.cached_progress(2015).expect("written by the fetch");
    assert_eq!(cached, fresh);
    assert_eq!(cached.stars.get(&1), Some(&2));
    assert_eq!(cached.stars.get(&3), Some(&0), "0 stars is known, not missing");
    assert_eq!(cached.user.as_deref(), Some("Test Shepherd"));
    assert!(at >= before - chrono::Duration::seconds(1) && at <= chrono::Utc::now());
    assert!(dir.path().join("aoc/2015/progress.toml").is_file());

    // refresh_progress ignores the 15-minute calendar TTL; progress() honours it.
    p.refresh_progress(2015).await.unwrap();
    m.assert_calls_async(2).await;
    p.progress(2015).await.unwrap();
    m.assert_calls_async(2).await;

    // An old calendar: progress() re-fetches, cached_progress still answers (no TTL, no request).
    let old = std::time::SystemTime::now() - Duration::from_secs(24 * 3600);
    let f = std::fs::File::options().write(true).open(dir.path().join("aoc/2015/calendar.html")).unwrap();
    f.set_modified(old).unwrap();
    drop(f);
    assert!(p.cached_progress(2015).is_some());
    m.assert_calls_async(2).await;
    p.progress(2015).await.unwrap();
    m.assert_calls_async(3).await;

    // Other years / pre-2015 are unknown.
    assert!(p.cached_progress(2016).is_none());
    assert!(p.cached_progress(2014).is_none());
}

#[tokio::test]
async fn cached_progress_falls_back_to_calendar_html() {
    let server = MockServer::start_async().await;
    let dir = tempfile::tempdir().unwrap();
    let p = provider(&server, dir.path(), 0.0, None);
    let path = dir.path().join("aoc/2015/calendar.html");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, CALENDAR).unwrap();
    let (prog, _) = p.cached_progress(2015).expect("calendar.html from an older cache");
    assert_eq!(prog.stars.get(&2), Some(&1));
    // A corrupt progress.toml is ignored in favour of the calendar.
    std::fs::write(dir.path().join("aoc/2015/progress.toml"), "not = [valid").unwrap();
    assert!(p.cached_progress(2015).is_some());
}

#[tokio::test]
async fn refresh_progress_errors_leave_cache_alone() {
    let server = MockServer::start_async().await;
    let ok = server
        .mock_async(|when, then| {
            when.method(GET).path("/2015");
            then.status(200).body(CALENDAR);
        })
        .await;
    let dir = tempfile::tempdir().unwrap();
    let p = provider(&server, dir.path(), 0.0, Some("tok"));
    p.refresh_progress(2015).await.unwrap();
    ok.delete_async().await;
    server
        .mock_async(|when, then| {
            when.method(GET).path("/2015");
            then.status(500);
        })
        .await;
    assert!(matches!(p.refresh_progress(2015).await, Err(ProviderError::Network(_))));
    assert_eq!(p.cached_progress(2015).unwrap().0.stars.get(&1), Some(&2));
    // No token: NotAuthenticated, cache untouched.
    let anon = provider(&server, dir.path(), 0.0, None);
    assert!(matches!(anon.refresh_progress(2015).await, Err(ProviderError::NotAuthenticated)));
    assert!(anon.cached_progress(2015).is_some());
    // A future year is never requested.
    assert!(matches!(anon.refresh_progress(2999).await, Err(ProviderError::Locked(_))));
}

#[tokio::test]
async fn has_cached_description_tracks_description_html() {
    let server = MockServer::start_async().await;
    server
        .mock_async(|when, then| {
            when.method(GET).path("/2015/day/1");
            then.status(200).body(DAY_PART1);
        })
        .await;
    let dir = tempfile::tempdir().unwrap();
    let p = provider(&server, dir.path(), 0.0, Some("tok"));
    let id = PuzzleId::aoc(2015, 1);
    assert!(!p.has_cached_description(&id));
    let _ = p.input(&id).await; // an input alone doesn't count as "read"
    assert!(!p.has_cached_description(&id));
    p.description(&id, false).await.unwrap();
    assert!(p.has_cached_description(&id));
    assert!(!p.has_cached_description(&PuzzleId::aoc(2015, 2)));
}
