//! Private leaderboards: parsing (invented fixtures) and the client's debounce/cache rules
//! against httpmock (never the real site).

use adv_core::config::AocConfig;
use adv_core::provider::{Provider, ProviderError};
use adv_provider::aoc::{AocProvider, latest_year, parse};
use httpmock::prelude::*;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

const PRIVATE: &str = include_str!("fixtures/private_leaderboards.html");
const BOARD: &str = include_str!("fixtures/leaderboard.json");
const LOGGED_OUT: &str = include_str!("fixtures/day_logged_out.html");
const UA: &str = "adv-test/1.0 (+test@example.invalid)";

fn provider(server: &MockServer, cache: &std::path::Path, token: Option<&str>) -> AocProvider {
    let config = AocConfig { user_agent: UA.into(), throttle_secs: 0.0, base_url: server.base_url() };
    let token = token.map(str::to_string);
    AocProvider::new(config, cache.to_path_buf(), Arc::new(move || token.clone()))
}

fn year() -> u32 {
    latest_year(chrono::Utc::now())
}

/// Pretend `path` was written `ago` ago.
fn age(path: &std::path::Path, ago: Duration) {
    let f = std::fs::File::options().write(true).open(path).unwrap();
    f.set_modified(SystemTime::now() - ago).unwrap();
}

// ------------------------------------------------------------------------------- parsing

#[test]
fn private_page_lists_boards_and_me() {
    let m = parse::private_leaderboards(PRIVATE).unwrap();
    assert_eq!(m.me.as_deref(), Some("4242"));
    let boards: Vec<(&str, &str)> = m.boards.iter().map(|b| (b.id.as_str(), b.name.as_str())).collect();
    assert_eq!(
        boards,
        vec![("4242", "Your private leaderboard"), ("1001", "Flock of Coders (12 members)"), ("777", "Barn Owls"),]
    );
}

#[test]
fn anonymous_id_from_settings() {
    let html = r#"<html><main><form><label><input type="radio" name="display_name" value="anon"/>(anonymous user #31337)</label></form></main></html>"#;
    assert_eq!(parse::anonymous_id(html).as_deref(), Some("31337"));
    assert_eq!(parse::anonymous_id("<html><main>nothing</main></html>"), None);
}

#[test]
fn leaderboard_json_tolerates_numbers_strings_and_nulls() {
    let b = parse::leaderboard_json(2024, "1001", BOARD).unwrap();
    assert_eq!((b.set, b.owner_id.as_str(), b.members.len()), (2024, "1001", 3));
    let me = b.members.iter().find(|m| m.id == "4242").unwrap();
    assert_eq!((me.local_score, me.stars), (14, 3));
    assert_eq!(me.days.iter().map(|(d, s)| (*d, *s)).collect::<Vec<_>>(), vec![(1, 2), (2, 1)]);
    assert_eq!(me.last_star.unwrap().timestamp(), 1733200000);
    let owner = b.members.iter().find(|m| m.id == "1001").unwrap();
    assert_eq!(owner.last_star.unwrap().timestamp(), 1733150000, "string timestamps parse");
    let anon = b.members.iter().find(|m| m.id == "5").unwrap();
    assert_eq!((anon.name.clone(), anon.last_star, anon.display_name()), (None, None, "(anonymous user #5)".into()));
    // Ranking: owner (20) first, me second, the anonymous member last.
    assert_eq!(b.position(Some("4242"), None), Some((2, 3)));
    assert!(matches!(parse::leaderboard_json(2024, "1", "<html>"), Err(ProviderError::Parse(_))));
    assert!(matches!(parse::leaderboard_json(2024, "1", "{}"), Err(ProviderError::Parse(_))));
}

#[test]
fn join_codes() {
    assert_eq!(parse::join_code_board(" 1001-0a1b2c3d ").as_deref(), Some("1001"));
    assert_eq!(parse::join_code_board("abc-123"), None);
    assert_eq!(parse::join_code_board("1001"), None);
    assert_eq!(parse::join_code_board("1001-"), None);
    assert_eq!(parse::join_code_board("1001-a b"), None);
}

// ------------------------------------------------------------------------------- client

#[tokio::test]
async fn memberships_are_debounced_and_cached() {
    let server = MockServer::start_async().await;
    let y = year();
    let page = server
        .mock_async(|when, then| {
            when.method(GET).path(format!("/{y}/leaderboard/private")).header("cookie", "session=tok");
            then.status(200).body(PRIVATE);
        })
        .await;
    let dir = tempfile::tempdir().unwrap();
    let p = provider(&server, dir.path(), Some("tok"));
    assert!(p.cached_memberships().is_none());
    let (m, _) = p.memberships().await.unwrap();
    assert_eq!(m.boards.len(), 3);
    // Inside the window: the cache answers.
    p.memberships().await.unwrap();
    page.assert_calls_async(1).await;
    assert_eq!(p.cached_memberships().unwrap().0, m);
    // Past the window (an old fetched_at in the file): fetched again.
    let path = p.memberships_cache_path();
    let text = std::fs::read_to_string(&path).unwrap();
    let old = (chrono::Utc::now() - chrono::Duration::minutes(16)).to_rfc3339();
    let text = text
        .lines()
        .map(|l| if l.starts_with("fetched_at") { format!("fetched_at = {old}") } else { l.to_string() })
        .collect::<Vec<_>>()
        .join("\n");
    std::fs::write(&path, text).unwrap();
    p.memberships().await.unwrap();
    page.assert_calls_async(2).await;
}

#[tokio::test]
async fn me_falls_back_to_settings_once() {
    let server = MockServer::start_async().await;
    let y = year();
    let page = server
        .mock_async(|when, then| {
            when.method(GET).path(format!("/{y}/leaderboard/private"));
            then.status(200).body(PRIVATE.replace("4242-0a1b2c3d", "(hidden)"));
        })
        .await;
    let settings = server
        .mock_async(|when, then| {
            when.method(GET).path("/settings");
            then.status(200).body("<html><main>(anonymous user #4242)</main></html>");
        })
        .await;
    server
        .mock_async(|when, then| {
            when.method(POST).path(format!("/{y}/leaderboard/private/join"));
            then.status(200).body(PRIVATE);
        })
        .await;
    let dir = tempfile::tempdir().unwrap();
    let p = provider(&server, dir.path(), Some("tok"));
    assert_eq!(p.memberships().await.unwrap().0.me.as_deref(), Some("4242"));
    // A later (forced, by a join) fetch keeps the known id instead of asking again.
    p.join_leaderboard("777-abcdef01").await.unwrap();
    page.assert_calls_async(2).await;
    settings.assert_calls_async(1).await;
    assert_eq!(p.cached_memberships().unwrap().0.me.as_deref(), Some("4242"));
}

#[tokio::test]
async fn leaderboard_is_debounced_cached_and_guarded() {
    let server = MockServer::start_async().await;
    let y = year();
    let json = server
        .mock_async(|when, then| {
            when.method(GET).path(format!("/{y}/leaderboard/private/view/1001.json")).header("user-agent", UA);
            then.status(200).body(BOARD);
        })
        .await;
    let dir = tempfile::tempdir().unwrap();
    let p = provider(&server, dir.path(), Some("tok"));
    assert!(p.cached_leaderboard(y, "1001").is_none());
    let (b, _) = p.leaderboard(y, "1001").await.unwrap();
    assert_eq!(b.members.len(), 3);
    p.leaderboard(y, "1001").await.unwrap();
    json.assert_calls_async(1).await;
    let path = p.leaderboard_cache_path(y, "1001");
    assert!(path.ends_with(format!("aoc/{y}/leaderboards/1001.json")));
    // Old cache: still served by cached_leaderboard, re-fetched by leaderboard.
    age(&path, Duration::from_secs(16 * 60));
    assert!(p.cached_leaderboard(y, "1001").is_some());
    p.leaderboard(y, "1001").await.unwrap();
    json.assert_calls_async(2).await;
    // Guards: no request for a future year, an odd id, or without a token.
    assert!(matches!(p.leaderboard(y + 1, "1001").await, Err(ProviderError::Locked(_))));
    assert!(matches!(p.leaderboard(y, "../x").await, Err(ProviderError::NotFound)));
    assert!(matches!(p.leaderboard(2014, "1001").await, Err(ProviderError::NotFound)));
    let anon = provider(&server, tempfile::tempdir().unwrap().path(), None);
    assert!(matches!(anon.leaderboard(y, "1001").await, Err(ProviderError::NotAuthenticated)));
    json.assert_calls_async(2).await;
}

#[tokio::test]
async fn html_instead_of_json_is_not_a_member_or_logged_out() {
    let server = MockServer::start_async().await;
    let y = year();
    server
        .mock_async(|when, then| {
            when.method(GET).path(format!("/{y}/leaderboard/private/view/9.json"));
            then.status(200).body(PRIVATE);
        })
        .await;
    server
        .mock_async(|when, then| {
            when.method(GET).path(format!("/{y}/leaderboard/private/view/8.json"));
            then.status(200).body(LOGGED_OUT);
        })
        .await;
    let dir = tempfile::tempdir().unwrap();
    let p = provider(&server, dir.path(), Some("tok"));
    assert!(matches!(p.leaderboard(y, "9").await, Err(ProviderError::Rejected(_))));
    assert!(matches!(p.leaderboard(y, "8").await, Err(ProviderError::SessionExpired)));
    assert!(p.cached_leaderboard(y, "9").is_none());
}

#[tokio::test]
async fn join_posts_the_code_and_checks_membership() {
    let server = MockServer::start_async().await;
    let y = year();
    let post = server
        .mock_async(|when, then| {
            when.method(POST)
                .path(format!("/{y}/leaderboard/private/join"))
                .header("content-type", "application/x-www-form-urlencoded")
                .body("code=1001-0a1b2c3d");
            then.status(200).body(PRIVATE);
        })
        .await;
    let bad = server
        .mock_async(|when, then| {
            when.method(POST).path(format!("/{y}/leaderboard/private/join")).body("code=55-ffffffff");
            then.status(200).body(
                "<html><header><div class=\"user\">Test Shepherd</div></header><main><p>That code doesn't seem to be valid.</p></main></html>",
            );
        })
        .await;
    let page = server
        .mock_async(|when, then| {
            when.method(GET).path(format!("/{y}/leaderboard/private"));
            then.status(200).body(PRIVATE);
        })
        .await;
    let dir = tempfile::tempdir().unwrap();
    let p = provider(&server, dir.path(), Some("tok"));
    let joined = p.join_leaderboard(" 1001-0a1b2c3d ").await.unwrap();
    assert_eq!((joined.id.as_str(), joined.name.as_str()), ("1001", "Flock of Coders (12 members)"));
    post.assert_calls_async(1).await;
    // Membership is re-fetched right away, whatever the debounce says.
    let err = p.join_leaderboard("55-ffffffff").await.unwrap_err();
    assert!(matches!(&err, ProviderError::Rejected(m) if m.contains("doesn't seem to be valid")), "{err}");
    bad.assert_calls_async(1).await;
    page.assert_calls_async(2).await;
    // A malformed code is refused without a request.
    assert!(matches!(p.join_leaderboard("hello").await, Err(ProviderError::Rejected(_))));
    page.assert_calls_async(2).await;
}
