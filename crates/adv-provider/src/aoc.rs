//! Advent of Code provider. **Contract (wave 0); implementation WP 1d.**
//!
//! Rules this module must follow:
//! * Never request a locked puzzle (unlock = Dec N 00:00 America/New_York; days per year: 25 up to
//!   2024, 12 from 2025).
//! * Throttle all requests globally (`AocConfig::throttle_secs`).
//! * Cache under `<cache_dir>/aoc/<year>/<day:02>/`: `input.txt` (never re-fetched),
//!   `description.html` (re-fetched only when `refresh` and a part may have become visible),
//!   `samples.toml` (extracted). Progress pages are cached for 15 minutes (`calendar.html`), and
//!   every fetched calendar is also summarised in `<year>/progress.toml` (stars, user,
//!   `fetched_at`), which [`Provider::cached_progress`] reads without any TTL.
//! * Send the configured User-Agent and the `session` cookie.
//! * Logged-out pages (no "[Log Out]" link / redirects to login) → `ProviderError::SessionExpired`.

use adv_core::config::AocConfig;
use adv_core::leaderboard::{BoardRef, Leaderboard, Member, Memberships};
use adv_core::provider::*;
use adv_core::{EventId, PartRef, PuzzleId};
use chrono::{DateTime, Datelike, TimeZone, Utc};
use chrono_tz::America::New_York;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant, SystemTime};

/// Supplies the session token on demand (so re-login takes effect without restarting).
pub type TokenFn = Arc<dyn Fn() -> Option<String> + Send + Sync>;

/// First Advent of Code year.
pub const FIRST_YEAR: u32 = 2015;
/// How long the cached `/<year>` calendar page counts as fresh.
pub const CALENDAR_TTL: Duration = Duration::from_secs(15 * 60);

pub struct AocProvider {
    pub config: AocConfig,
    /// Root cache dir (the provider appends `aoc/...`).
    pub cache_dir: PathBuf,
    pub token: TokenFn,
}

impl AocProvider {
    /// **WP 1d.**
    pub fn new(config: AocConfig, cache_dir: PathBuf, token: TokenFn) -> Self {
        Self { config, cache_dir, token }
    }

    /// An adv-auth compatible token validator: fetches the current year's calendar with `token` and
    /// returns the user name, or `Err` if logged out. Exposed as a plain async fn so `adv-auth`
    /// does not depend on this crate; front ends wrap it in a `TokenValidator`. **WP 1d.**
    pub async fn validate_token(&self, token: &str) -> Result<Option<String>, ProviderError> {
        let token = token.trim();
        if token.is_empty() {
            return Err(ProviderError::NotAuthenticated);
        }
        let year = latest_year(Utc::now());
        let html = self.request(reqwest::Method::GET, &format!("/{year}"), token, None).await?;
        if !parse::is_logged_in(&html) {
            return Err(ProviderError::SessionExpired);
        }
        Ok(parse::calendar(year, &html)?.user)
    }

    /// `<cache_dir>/aoc/<year>/<day:02>/`.
    pub fn day_cache_dir(&self, id: &PuzzleId) -> PathBuf {
        self.cache_dir.join("aoc").join(id.set.to_string()).join(format!("{:02}", id.puzzle))
    }

    /// `<cache_dir>/aoc/<year>/calendar.html`.
    pub fn calendar_cache_path(&self, year: u32) -> PathBuf {
        self.cache_dir.join("aoc").join(year.to_string()).join("calendar.html")
    }

    /// `<cache_dir>/aoc/<year>/progress.toml`: the last fetched progress (no TTL).
    pub fn progress_cache_path(&self, year: u32) -> PathBuf {
        self.cache_dir.join("aoc").join(year.to_string()).join("progress.toml")
    }

    /// Fetch `/<year>` (no cache check), then update `calendar.html` and `progress.toml`.
    async fn fetch_calendar(&self, set: u32) -> Result<SetProgress, ProviderError> {
        let now = Utc::now();
        if set < FIRST_YEAR {
            return Err(ProviderError::NotFound);
        }
        if set > latest_year(now) {
            return Err(ProviderError::Locked(unlock_time(set, 1)));
        }
        let token = self.token()?;
        let html = self.request(reqwest::Method::GET, &format!("/{set}"), &token, None).await?;
        if !parse::is_logged_in(&html) {
            return Err(ProviderError::SessionExpired);
        }
        let progress = parse::calendar(set, &html)?;
        write_file(&self.calendar_cache_path(set), &html).await?;
        let file = ProgressFile::new(&progress, Utc::now());
        let text = toml::to_string(&file).map_err(std::io::Error::other)?;
        write_file_atomic(&self.progress_cache_path(set), &text).await?;
        Ok(progress)
    }

    /// `<cache_dir>/aoc/leaderboards.toml`: the boards the user belongs to (account-wide).
    pub fn memberships_cache_path(&self) -> PathBuf {
        self.cache_dir.join("aoc").join("leaderboards.toml")
    }

    /// `<cache_dir>/aoc/<year>/leaderboards/<id>.json`: the board's standings that year, as
    /// fetched (its mtime is the fetch time).
    pub fn leaderboard_cache_path(&self, year: u32, id: &str) -> PathBuf {
        self.cache_dir.join("aoc").join(year.to_string()).join("leaderboards").join(format!("{id}.json"))
    }

    /// Fetch `/<latest>/leaderboard/private` (plus `/settings` when the page doesn't show the
    /// user's id), then update `leaderboards.toml`. No debounce.
    async fn fetch_memberships(&self) -> Result<(Memberships, DateTime<Utc>), ProviderError> {
        let token = self.token()?;
        let year = latest_year(Utc::now());
        let html = self.request(reqwest::Method::GET, &format!("/{year}/leaderboard/private"), &token, None).await?;
        if !parse::is_logged_in(&html) {
            return Err(ProviderError::SessionExpired);
        }
        let mut m = parse::private_leaderboards(&html)?;
        if m.me.is_none() {
            // Who am I: the settings page offers "(anonymous user #<id>)" as a display name.
            // Kept from the previous fetch when known, so this costs one request per account.
            m.me = self.cached_memberships().and_then(|(c, _)| c.me);
            if m.me.is_none()
                && let Ok(settings) = self.request(reqwest::Method::GET, "/settings", &token, None).await
            {
                m.me = parse::anonymous_id(&settings);
            }
        }
        let now = Utc::now();
        let file = MembershipsFile { fetched_at: now, memberships: m.clone() };
        let text = toml::to_string(&file).map_err(std::io::Error::other)?;
        write_file_atomic(&self.memberships_cache_path(), &text).await?;
        Ok((m, now))
    }

    fn base(&self) -> &str {
        self.config.base_url.trim_end_matches('/')
    }

    fn token(&self) -> Result<String, ProviderError> {
        (self.token)().map(|t| t.trim().to_string()).filter(|t| !t.is_empty()).ok_or(ProviderError::NotAuthenticated)
    }

    /// Reject puzzles that don't exist (`NotFound`) or are still locked (`Locked`), without any IO.
    fn guard(&self, id: &PuzzleId, now: DateTime<Utc>) -> Result<(), ProviderError> {
        if id.event.as_str() != EventId::AOC
            || id.set < FIRST_YEAR
            || id.puzzle == 0
            || id.puzzle > days_in_year(id.set)
        {
            return Err(ProviderError::NotFound);
        }
        let unlock = unlock_time(id.set, id.puzzle);
        if now < unlock {
            return Err(ProviderError::Locked(unlock));
        }
        Ok(())
    }

    /// Wait for the global throttle slot of this base URL.
    async fn throttle(&self) {
        let slot = {
            let mut map = THROTTLES.lock().unwrap_or_else(|e| e.into_inner());
            map.entry(self.base().to_string()).or_default().clone()
        };
        let mut last = slot.lock().await;
        let secs = self.config.throttle_secs;
        let min =
            if secs.is_finite() && secs > 0.0 { Duration::from_secs_f64(secs.min(3600.0)) } else { Duration::ZERO };
        if let Some(t) = *last {
            let elapsed = t.elapsed();
            if elapsed < min {
                tokio::time::sleep(min - elapsed).await;
            }
        }
        *last = Some(Instant::now());
    }

    /// One throttled HTTP request; maps status codes to [`ProviderError`]s.
    async fn request(
        &self,
        method: reqwest::Method,
        path: &str,
        token: &str,
        form: Option<String>,
    ) -> Result<String, ProviderError> {
        self.throttle().await;
        let url = format!("{}{}", self.base(), path);
        tracing::debug!(%method, %url, "aoc request");
        let mut rb = client()
            .request(method, &url)
            .header(reqwest::header::COOKIE, format!("session={token}"))
            .header(reqwest::header::USER_AGENT, &self.config.user_agent);
        if let Some(body) = form {
            rb = rb.header(reqwest::header::CONTENT_TYPE, "application/x-www-form-urlencoded").body(body);
        }
        let resp = rb.send().await.map_err(|e| ProviderError::Network(e.to_string()))?;
        let status = resp.status();
        // Only redirects we refused to follow (to the login pages) arrive here as 3xx.
        if status.is_redirection() || is_login_path(resp.url().path()) {
            return Err(ProviderError::SessionExpired);
        }
        match status.as_u16() {
            404 => return Err(ProviderError::NotFound),
            // AoC answers 400 for a bad/expired session cookie (notably on `/input`).
            400 | 401 | 403 => return Err(ProviderError::SessionExpired),
            _ if !status.is_success() => {
                return Err(ProviderError::Network(format!("HTTP {status} from {url}")));
            }
            _ => {}
        }
        resp.text().await.map_err(|e| ProviderError::Network(e.to_string()))
    }

    fn page_url(&self, id: &PuzzleId) -> String {
        format!("{}/{}/day/{}", self.base(), id.set, id.puzzle)
    }

    fn build_description(
        &self,
        id: &PuzzleId,
        html: &str,
        fetched_at: DateTime<Utc>,
    ) -> Result<PuzzleDescription, ProviderError> {
        let mut d = parse::day_page_with_base(id, html, &self.page_url(id))?;
        d.fetched_at = fetched_at;
        Ok(d)
    }
}

/// Time of the last request to one base URL; held across the wait so requests serialize.
type ThrottleSlot = Arc<tokio::sync::Mutex<Option<Instant>>>;

/// Global (process-wide) throttle, keyed by base URL so every provider instance shares it.
static THROTTLES: LazyLock<Mutex<HashMap<String, ThrottleSlot>>> = LazyLock::new(Default::default);

fn is_login_path(path: &str) -> bool {
    path.contains("/auth/") || path.ends_with("/auth") || path.contains("/login")
}

/// Process-wide HTTP client. Cookies and the User-Agent are set per request; redirects to the
/// login pages are not followed (they mean the session is gone).
fn client() -> &'static reqwest::Client {
    static CLIENT: LazyLock<reqwest::Client> = LazyLock::new(|| {
        let policy = reqwest::redirect::Policy::custom(|attempt| {
            if is_login_path(attempt.url().path()) {
                attempt.stop()
            } else if attempt.previous().len() >= 5 {
                attempt.error("too many redirects")
            } else {
                attempt.follow()
            }
        });
        reqwest::Client::builder()
            .redirect(policy)
            .timeout(Duration::from_secs(30))
            .build()
            .expect("reqwest client builds")
    });
    &CLIENT
}

/// `application/x-www-form-urlencoded` encoding of one value.
pub fn form_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'*' => out.push(b as char),
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// Days in an AoC year.
pub fn days_in_year(year: u32) -> u32 {
    if year >= 2025 { 12 } else { 25 }
}

/// Midnight America/New_York on December `day` of `year`, in UTC.
pub fn unlock_time(year: u32, day: u32) -> DateTime<Utc> {
    let day = day.clamp(1, 31);
    New_York
        .with_ymd_and_hms(year as i32, 12, day, 0, 0, 0)
        .single()
        .expect("December midnight in New York is unambiguous (no DST)")
        .with_timezone(&Utc)
}

/// The latest year whose Dec 1 puzzle has unlocked at `now`.
pub fn latest_year(now: DateTime<Utc>) -> u32 {
    let y = now.with_timezone(&New_York).year() as u32;
    if now >= unlock_time(y, 1) { y } else { y - 1 }
}

/// Today's puzzle during Dec 1..=days_in_year (Eastern time), else `None`.
pub fn current_puzzle(now: DateTime<Utc>) -> Option<PuzzleId> {
    let e = now.with_timezone(&New_York);
    let (y, d) = (e.year() as u32, e.day());
    (e.month() == 12 && d <= days_in_year(y)).then(|| PuzzleId::aoc(y, d))
}

fn mtime_utc(path: &Path) -> Option<DateTime<Utc>> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok().map(DateTime::<Utc>::from)
}

async fn write_file(path: &Path, contents: &str) -> Result<(), ProviderError> {
    if let Some(parent) = path.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }
    tokio::fs::write(path, contents).await?;
    Ok(())
}

/// Write via a temporary sibling + rename, so a crash never leaves a half-written file.
async fn write_file_atomic(path: &Path, contents: &str) -> Result<(), ProviderError> {
    let tmp = path.with_extension("toml.tmp");
    write_file(&tmp, contents).await?;
    if let Err(e) = tokio::fs::rename(&tmp, path).await {
        let _ = tokio::fs::remove_file(&tmp).await;
        return Err(e.into());
    }
    Ok(())
}

/// On-disk form of `progress.toml` (TOML keys must be strings, so days are stringified).
#[derive(serde::Serialize, serde::Deserialize)]
struct ProgressFile {
    set: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    user: Option<String>,
    fetched_at: DateTime<Utc>,
    #[serde(default)]
    stars: std::collections::BTreeMap<String, u8>,
}

impl ProgressFile {
    fn new(p: &SetProgress, fetched_at: DateTime<Utc>) -> Self {
        Self {
            set: p.set,
            user: p.user.clone(),
            fetched_at,
            stars: p.stars.iter().map(|(d, s)| (d.to_string(), *s)).collect(),
        }
    }
    fn into_progress(self) -> SetProgress {
        SetProgress {
            set: self.set,
            stars: self.stars.into_iter().filter_map(|(d, s)| Some((d.parse().ok()?, s))).collect(),
            user: self.user,
        }
    }
}

/// On-disk form of `leaderboards.toml`.
#[derive(serde::Serialize, serde::Deserialize)]
struct MembershipsFile {
    fetched_at: DateTime<Utc>,
    #[serde(flatten)]
    memberships: Memberships,
}

/// Whether data fetched at `at` is still inside the debounce window.
fn fresh(at: DateTime<Utc>) -> bool {
    !adv_core::leaderboard::may_refresh(Some(at), Utc::now())
}

async fn write_samples(path: &Path, samples: &adv_core::samples::SampleSet) -> Result<(), ProviderError> {
    let text = toml::to_string(samples).map_err(std::io::Error::other)?;
    write_file(path, &text).await
}

/// Pure HTML parsing helpers (unit-testable against fixtures). **WP 1d.**
pub mod parse;

#[async_trait::async_trait]
impl Provider for AocProvider {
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
        days_in_year(set)
    }
    fn sets(&self, now: DateTime<Utc>) -> Vec<u32> {
        (FIRST_YEAR..=latest_year(now)).collect()
    }
    fn unlock_time(&self, id: &PuzzleId) -> DateTime<Utc> {
        unlock_time(id.set, id.puzzle)
    }
    fn current(&self, now: DateTime<Utc>) -> Option<PuzzleId> {
        current_puzzle(now)
    }
    fn web_url(&self, id: &PuzzleId) -> String {
        format!("{}/{}/day/{}", self.config.base_url, id.set, id.puzzle)
    }
    async fn description(&self, id: &PuzzleId, refresh: bool) -> Result<PuzzleDescription, ProviderError> {
        self.guard(id, Utc::now())?;
        let dir = self.day_cache_dir(id);
        let html_path = dir.join("description.html");
        let stale_path = dir.join(STALE_MARKER);
        let samples_path = dir.join("samples.toml");

        if let Ok(cached) = tokio::fs::read_to_string(&html_path).await {
            let stale = stale_path.exists();
            let complete = parse::split_day(&cached).map(|p| p.is_complete()).unwrap_or(false);
            if !stale && !(refresh && !complete) {
                let d = self.build_description(id, &cached, mtime_utc(&html_path).unwrap_or_else(Utc::now))?;
                if !samples_path.exists() {
                    write_samples(&samples_path, &d.samples).await?;
                }
                return Ok(d);
            }
        }

        let token = self.token()?;
        let html = self.request(reqwest::Method::GET, &format!("/{}/day/{}", id.set, id.puzzle), &token, None).await?;
        if !parse::is_logged_in(&html) {
            return Err(ProviderError::SessionExpired);
        }
        let d = self.build_description(id, &html, Utc::now())?;
        write_file(&html_path, &html).await?;
        write_samples(&samples_path, &d.samples).await?;
        let _ = tokio::fs::remove_file(&stale_path).await;
        Ok(d)
    }
    async fn input(&self, id: &PuzzleId) -> Result<String, ProviderError> {
        self.guard(id, Utc::now())?;
        let path = self.day_cache_dir(id).join("input.txt");
        if let Ok(cached) = tokio::fs::read_to_string(&path).await {
            return Ok(cached);
        }
        let token = self.token()?;
        let text =
            self.request(reqwest::Method::GET, &format!("/{}/day/{}/input", id.set, id.puzzle), &token, None).await?;
        write_file(&path, &text).await?;
        Ok(text)
    }
    async fn progress(&self, set: u32) -> Result<SetProgress, ProviderError> {
        if (FIRST_YEAR..=latest_year(Utc::now())).contains(&set) {
            let path = self.calendar_cache_path(set);
            let fresh = std::fs::metadata(&path)
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| SystemTime::now().duration_since(t).ok())
                .is_some_and(|age| age < CALENDAR_TTL);
            if fresh && let Ok(cached) = tokio::fs::read_to_string(&path).await {
                return parse::calendar(set, &cached);
            }
        }
        self.fetch_calendar(set).await
    }
    /// `progress.toml`, else (caches written before it existed) a parse of `calendar.html` with
    /// its mtime. No TTL, no network.
    fn cached_progress(&self, set: u32) -> Option<(SetProgress, DateTime<Utc>)> {
        if set < FIRST_YEAR {
            return None;
        }
        let from_toml = std::fs::read_to_string(self.progress_cache_path(set))
            .ok()
            .and_then(|t| toml::from_str::<ProgressFile>(&t).ok())
            .filter(|f| f.set == set)
            .map(|f| {
                let at = f.fetched_at;
                (f.into_progress(), at)
            });
        from_toml.or_else(|| {
            let path = self.calendar_cache_path(set);
            let html = std::fs::read_to_string(&path).ok()?;
            let p = parse::calendar(set, &html).ok()?;
            Some((p, mtime_utc(&path)?))
        })
    }
    fn has_cached_description(&self, id: &PuzzleId) -> bool {
        id.event.as_str() == EventId::AOC && self.day_cache_dir(id).join("description.html").is_file()
    }
    async fn refresh_progress(&self, set: u32) -> Result<SetProgress, ProviderError> {
        self.fetch_calendar(set).await
    }
    async fn submit(&self, part: &PartRef, answer: &str) -> Result<SubmitOutcome, ProviderError> {
        let id = &part.puzzle;
        self.guard(id, Utc::now())?;
        if !(1..=self.parts_per_puzzle()).contains(&part.part) {
            return Err(ProviderError::NotFound);
        }
        let token = self.token()?;
        let body = format!("level={}&answer={}", part.part, form_encode(answer.trim()));
        let html = self
            .request(reqwest::Method::POST, &format!("/{}/day/{}/answer", id.set, id.puzzle), &token, Some(body))
            .await?;
        let outcome = match parse::submit_response(&html) {
            Ok(o) => o,
            Err(_) if !parse::is_logged_in(&html) => return Err(ProviderError::SessionExpired),
            Err(e) => return Err(e),
        };
        // Correct: a star (and maybe part 2) appeared. WrongLevel: the cached page is out of date
        // (solved elsewhere). Either way, drop the calendar cache and mark the description stale.
        if matches!(outcome, SubmitOutcome::Correct | SubmitOutcome::WrongLevel) {
            let _ = tokio::fs::remove_file(self.calendar_cache_path(id.set)).await;
            let dir = self.day_cache_dir(id);
            if dir.join("description.html").exists() {
                write_file(&dir.join(STALE_MARKER), "").await?;
            }
        }
        Ok(outcome)
    }

    async fn memberships(&self) -> Result<(Memberships, DateTime<Utc>), ProviderError> {
        if let Some((m, at)) = self.cached_memberships()
            && fresh(at)
        {
            return Ok((m, at));
        }
        self.fetch_memberships().await
    }

    fn cached_memberships(&self) -> Option<(Memberships, DateTime<Utc>)> {
        let text = std::fs::read_to_string(self.memberships_cache_path()).ok()?;
        let f: MembershipsFile = toml::from_str(&text).ok()?;
        Some((f.memberships, f.fetched_at))
    }

    async fn leaderboard(&self, set: u32, id: &str) -> Result<(Leaderboard, DateTime<Utc>), ProviderError> {
        if set < FIRST_YEAR || id.is_empty() || !id.bytes().all(|b| b.is_ascii_digit()) {
            return Err(ProviderError::NotFound);
        }
        if set > latest_year(Utc::now()) {
            return Err(ProviderError::Locked(unlock_time(set, 1)));
        }
        if let Some((b, at)) = self.cached_leaderboard(set, id)
            && fresh(at)
        {
            return Ok((b, at));
        }
        let token = self.token()?;
        let body = self
            .request(reqwest::Method::GET, &format!("/{set}/leaderboard/private/view/{id}.json"), &token, None)
            .await?;
        // Not a member (or no such board): AoC answers with an HTML page instead of JSON.
        if body.trim_start().starts_with('<') {
            if !parse::is_logged_in(&body) {
                return Err(ProviderError::SessionExpired);
            }
            return Err(ProviderError::Rejected(format!("leaderboard {id}: not a member (or no such leaderboard)")));
        }
        let board = parse::leaderboard_json(set, id, &body)?;
        write_file(&self.leaderboard_cache_path(set, id), &body).await?;
        Ok((board, Utc::now()))
    }

    fn cached_leaderboard(&self, set: u32, id: &str) -> Option<(Leaderboard, DateTime<Utc>)> {
        let path = self.leaderboard_cache_path(set, id);
        let text = std::fs::read_to_string(&path).ok()?;
        let board = parse::leaderboard_json(set, id, &text).ok()?;
        Some((board, mtime_utc(&path)?))
    }

    async fn join_leaderboard(&self, code: &str) -> Result<BoardRef, ProviderError> {
        let code = code.trim();
        let Some(board) = parse::join_code_board(code) else {
            return Err(ProviderError::Rejected(format!(
                "`{code}` doesn't look like a join code (they look like 123456-0a1b2c3d)"
            )));
        };
        let token = self.token()?;
        let year = latest_year(Utc::now());
        let html = self
            .request(
                reqwest::Method::POST,
                &format!("/{year}/leaderboard/private/join"),
                &token,
                Some(format!("code={}", form_encode(code))),
            )
            .await?;
        if !parse::is_logged_in(&html) {
            return Err(ProviderError::SessionExpired);
        }
        // Whatever the response page says, membership is the proof.
        let (m, _) = self.fetch_memberships().await?;
        match m.boards.into_iter().find(|b| b.id == board) {
            Some(b) => Ok(b),
            None => {
                let said = parse::main_text(&html);
                Err(ProviderError::Rejected(if said.is_empty() {
                    format!("joining with `{code}` didn't work (the code may be wrong or the leaderboard full)")
                } else {
                    format!("joining with `{code}` didn't work: {said}")
                }))
            }
        }
    }

    fn leaderboard_url(&self, set: u32, id: &str) -> Option<String> {
        Some(format!("{}/{set}/leaderboard/private/view/{id}", self.base()))
    }
}

/// Marker file next to `description.html`: the next `description()` call re-fetches.
pub const STALE_MARKER: &str = "description.stale";
