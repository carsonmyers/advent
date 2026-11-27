# adv-provider — guide
**Purpose / where it fits:** implementations of `adv_core::provider::Provider`. Right now that is
only [`AocProvider`](src/aoc.rs:33), the Advent of Code client. It covers HTTP (throttled, with
cookie and User-Agent), the on-disk cache, unlock rules, HTML → `Doc` conversion, sample/answer
extraction, progress (stars) and answer submission. Front ends reach it through `adv-app`.
`adv-auth` uses [`validate_token`](src/aoc.rs:49) (wrapped in a `TokenValidator`) to check a
session cookie.

## Module map
| file | key items |
|---|---|
| [src/aoc.rs](src/aoc.rs) | `AocProvider` (+ `day_cache_dir`, `calendar_cache_path`, `progress_cache_path`, `validate_token`), `TokenFn`, `days_in_year`, `unlock_time` (`:245`), `latest_year` (`:255`), `current_puzzle` (`:261`), `form_encode` (`:227`), `FIRST_YEAR`, `CALENDAR_TTL`, `STALE_MARKER`; private `fetch_calendar` (`:78`), `throttle` (`:124`), `request` (`:143`), `client` (`:206`), `ProgressFile` (`:292`); the `Provider` impl (`description :353`, `input :383`, `progress :395`, `cached_progress :411`, `has_cached_description :430`, `refresh_progress :433`, `submit :436`) |
| [src/aoc/parse.rs](src/aoc/parse.rs) | pure functions: `day_page` / `day_page_with_base` (`:115`), `article_to_doc` / `article_to_doc_with_base` (`:152`), `extract_samples` (`:481`), `calendar` (`:524`), `is_logged_in` (`:576`), `submit_response` (`:592`), `resolve_url` (`:366`), `DEFAULT_BASE_URL` |

## Data flow & concurrency model
Every network call goes through `AocProvider::request`:
1. **Guard** (`guard`): unknown puzzles (other event, year < 2015, day 0 or > `days_in_year`) →
   `NotFound`; puzzles with `now < unlock_time` → `Locked(unlock)`. This runs **before** the
   token check or any IO, so a locked puzzle is never requested.
2. **Token**: `TokenFn` is called each time, so a re-login takes effect at once. `None` or a blank
   token → `NotAuthenticated`, with no request made.
3. **Throttle**: a process-wide map from base URL to `tokio::Mutex<Option<Instant>>`. The mutex
   is held while sleeping, so concurrent callers queue up and requests are at least
   `config.throttle_secs` apart, even across several `AocProvider` instances. Tests use distinct
   httpmock ports, so they don't slow each other down.
4. **HTTP**: one shared `reqwest::Client` (rustls). Each request sets `Cookie: session=<token>`
   and `User-Agent: config.user_agent` (and a form content type for POSTs). Redirects to
   `/auth/…` or `…/login` are *not* followed.
5. **Status mapping**: a 3xx (refused redirect), or a final URL on a login path → `SessionExpired`;
   404 → `NotFound`; 400/401/403 → `SessionExpired` (AoC's `/input` returns 400 for a bad
   session); any other non-2xx → `Network`.
6. **Logged-out pages**: HTML pages (day, calendar, validate) are checked with `is_logged_in`
   (a `[Log Out]` link, an `/auth/logout` href or `div.user`). A logged-out page →
   `SessionExpired`, and it is not cached. For submit, a response that fails to parse *and* is
   logged out → `SessionExpired`.

### Cache rules (`<cache_dir>/aoc/<year>/…`)
| file | rule |
|---|---|
| `<day:02>/input.txt` | fetched once, never again |
| `<day:02>/description.html` | used as-is, unless (a) `description.stale` exists, or (b) `refresh == true` **and** the cached page isn't *complete*. Complete means both parts show "Your puzzle answer was", or `p.day-success` is present (day 25). Re-fetched pages are parsed before they are written. |
| `<day:02>/samples.toml` | the extracted `SampleSet` (toml + serde), rewritten on every fetch and created on a cache hit if missing. The user overrides in `.adv/puzzles/...` are not this crate's job (`SampleSet::merged`, WP 1a). |
| `<day:02>/description.stale` | written after a `Correct` or `WrongLevel` submit, when a description is cached. Removed after the next successful fetch. |
| `calendar.html` | `progress()` cache. It is fresh while its mtime is less than 15 min old, and deleted after a `Correct`/`WrongLevel` submit. Rewritten by every calendar fetch. |
| `progress.toml` | the last fetched progress of the year, with **no TTL**: `set`, `user` (optional), `fetched_at` (RFC 3339), and `[stars]` mapping day (as a string key, TOML requires it) → 0..=2. Written atomically (temp file + rename) by every calendar fetch, i.e. by `progress()` on a cache miss and by `refresh_progress()`. Not deleted by a submit: stale stars are better than unknown ones, and the engine re-fetches after a Correct submit. |

Progress API:
* `progress(year)`: the 15-minute `calendar.html` cache, else a fetch.
* `refresh_progress(year)`: always fetches (no TTL), same guards (pre-2015 → `NotFound`, future → `Locked`,
  no token → `NotAuthenticated`, all without a request). On error neither cache file changes.
* `cached_progress(year)`: sync, no network, no TTL. Reads `progress.toml` → `(SetProgress, fetched_at)`;
  if it is missing, corrupt or for another year, falls back to parsing `calendar.html` with its mtime
  as `fetched_at` (caches written before `progress.toml` existed). `None` = never fetched (unknown, not 0).
* `has_cached_description(id)`: `<day:02>/description.html` exists. A cached `input.txt` alone doesn't
  count as "read".

`PuzzleDescription::fetched_at` is the fetch time, or the cached file's mtime on a cache hit.

### Unlock rules
* `unlock_time(y, d)` = Dec `d` 00:00 America/New_York (always EST, UTC-5), via chrono-tz.
* `days_in_year`: 25 up to 2024, 12 from 2025.
* `sets(now)` = `2015..=latest_year(now)`. The latest year is the Eastern-time year once its Dec 1
  has unlocked, otherwise the year before.
* `current(now)` = today's puzzle when the Eastern date is Dec 1..=`days_in_year`, otherwise `None`.
* `progress(year)` for a year after `latest_year` → `Locked(Dec 1 of that year)`.

### Day page parsing
* Title: the first `article.day-desc h2`, `--- Day N: Title ---` → `Title`.
* Parts: each `article.day-desc`, in order (part 1, part 2).
* Answers: the first `<p>` after each article (before the next article) whose text starts with
  "Your puzzle answer was" → the text of its `<code>`.
* Doc conversion (`article_to_doc`):
  * Blocks: `h1..h6` → Heading, `p` → Para, `pre` → Code (plain text, entities decoded),
    `ul`/`ol` → List, `hr` → Rule. Container elements (`div`, …) are recursed into. Stray
    inline content at block level becomes a Para.
  * Inlines: `em` → Em, or CodeEm if it contains `code`. `code` → Code, or CodeEm if it contains
    `em` (mixed `code` content is split into Code and CodeEm runs). `a` → Link, with relative
    URLs resolved against the page URL `<base_url>/<y>/day/<d>`. Other elements are transparent.
  * Whitespace is collapsed and trimmed at block edges.

### Sample-extraction heuristics (`extract_samples`)
Per article (index 0 = part 1, index 1 = part 2):
1. Walk the article in document order. Remember the latest `<p>` whose text contains "example"
   (case-insensitive). Every `<pre><code>` after such a paragraph is a candidate, tagged with that
   paragraph's text.
2. **Part 1 input**: the first candidate, or else the article's first `<pre><code>`.
3. **Expected answer**: the **last** `code > em` / `em > code` in the article that is not inside a
   `<pre>`. Highlighted bits of sample blocks are ignored.
4. **Part 2 input**: the first candidate whose "example" paragraph doesn't refer back ("above",
   "same", "previous", "earlier", "before"). Otherwise part 2 reuses part 1's input, with part 2's
   expected answer; if there is no part 2 expected answer either, no part 2 sample is added.
5. The input text comes from the HTML parser, so `&lt;`, `&gt;` and `&amp;` are decoded. A
   trailing newline is kept, and one is added if the block lacks it.

### Calendar / submit parsing
* `calendar`: each `a[class*=calendar-day]` link. The day number comes from the `calendar-dayN`
  class (or from the href `/day/N`). Stars: `calendar-verycomplete` = 2, `calendar-complete` = 1,
  otherwise 0. Locked days (rendered as `<span>`) are absent. User: the text of `div.user`, with
  any "(AoC++)" badge and trailing `N*` star count removed.
* `submit_response` reads the text of `<main>`, lowercased, with curly apostrophes normalised:
  * "that's the right answer" → `Correct`.
  * "you don't seem to be solving the right level" → `WrongLevel`.
  * "you gave an answer too recently" → `RateLimited`, with the wait taken from
    "you have [Nm] [Ns] left to wait".
  * "that's not the right answer" → `Wrong`. The hint comes from "your answer is too high/low";
    the wait comes from "please wait (one|N) minute(s)/second(s)".
  * Anything else → `ProviderError::Parse`.
* Submit form: POST `<base>/<y>/day/<d>/answer` with body `level=<part>&answer=<urlencoded
  trimmed answer>`.

## Extension points
* **New provider (another event):** add `src/<event>.rs` with a type implementing
  `adv_core::provider::Provider`, and export it from `src/lib.rs`. Reuse the patterns here: a
  guard before IO, a global throttle, the cache under `<cache_dir>/<event>/…`, and pure parsing
  in a submodule tested against invented fixtures.
* **AoC markup changes:** every selector and regex is a `static` at the top of
  [src/aoc/parse.rs](src/aoc/parse.rs). Adjust it there and add a fixture.

## Testing
`cargo test -p adv-provider` (no network). `cargo clippy -p adv-provider --all-targets` is clean.
* `tests/parse.rs`:
  * doc conversion (headings, paragraphs, lists, code, Em/Code/CodeEm, links absolutized)
  * URL resolution
  * samples: the "example" paragraph beats an earlier decoy, part 2 reuse, part 2 new example
    skipping a "see above" block, entity decoding, trailing newline, `<pre>` ems ignored
  * answers shown, title, calendar stars and user variants, logged-in detection
  * every submit variant and the unknown → `Parse` case
* `tests/unlock.rs`: 25 vs 12 days, the Eastern midnight boundary, `current` edges (Nov 30
  23:59 ET, Dec 25 late evening, day 13 of 2025), and `sets` around Dec 1 and New Year.
* `tests/client.rs` (httpmock):
  * cookie and UA headers sent; the input cache prevents a second request
  * 400 → `SessionExpired`, 404 → `NotFound`, no token → `NotAuthenticated` (0 hits)
  * locked/nonexistent puzzles → 0 hits
  * description cache and the refresh-if-incomplete rule; `samples.toml` written
  * logged-out page → `SessionExpired`, not cached; redirect to `/auth/login` → `SessionExpired`
    (not followed)
  * calendar cache
  * `cached_progress`: none before a fetch, written by `refresh_progress` (0-star days kept, user,
    `fetched_at`), no TTL (an old calendar still answers while `progress()` re-fetches),
    `calendar.html` fallback, corrupt `progress.toml` ignored; `refresh_progress` ignores the TTL;
    errors (500, no token, future year) leave the cache alone; `has_cached_description`
  * submit form encoding and headers; a Correct submit invalidates the calendar and marks the
    description stale
  * throttle spacing (0.15 s, 3 requests ≥ 0.3 s; shared across instances); `validate_token`
    uses its argument
* Fixtures (`tests/fixtures/*.html`) are **invented** puzzles ("Counting Sheep", "Woolly
  Arithmetic", "Fence Posts") that mimic AoC's page structure. Real AoC text is copyrighted;
  never commit it.

## Known limitations / TODO
* `days_in_year` is hardcoded (the plan says "confirmed from the calendar page"). The calendar's
  link count is available in `SetProgress::stars` if a future year differs.
* Calendar parsing assumes the 2015–2024 `calendar-dayN` / `calendar-(very)complete` classes. The
  2025 calendar markup was not verified against the live site; if it differs, only
  `parse::calendar` needs to change.
* The "refers back" words in the part 2 heuristic are English keyword guesses. Users can override
  samples in `.adv/puzzles/...`.
* The throttle is per process. Two `adv` processes running at once each keep their own spacing.
* Day 25 part 2 (a free star) is handled like any other part. Whether to submit is the caller's
  decision.
