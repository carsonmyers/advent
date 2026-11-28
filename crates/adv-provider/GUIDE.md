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

### Private leaderboards
Membership is per account and spans every year; standings are per year. AoC asks tools to fetch
private leaderboards **at most once every 15 minutes**, so every leaderboard fetch is debounced in
the provider (`adv_core::leaderboard::LEADERBOARD_MIN_AGE`): while the cached copy is younger, it is
returned and nothing is requested, whoever asks. Callers can therefore call on every view.

| file | rule |
|---|---|
| `aoc/leaderboards.toml` | `memberships()`: `fetched_at`, `me` (your member id), `[[boards]]` (`id`, `name`). Fetched from `/<latest year>/leaderboard/private`; re-fetched once older than 15 min, and right after a join |
| `aoc/<year>/leaderboards/<id>.json` | `leaderboard(year, id)`: the JSON as served by `/<year>/leaderboard/private/view/<id>.json`; its mtime is the fetch time; re-fetched once older than 15 min |

* `cached_memberships()` / `cached_leaderboard(year, id)`: no network, any age.
* **Who you are:** the prefix of your own join code (`<id>-<hex>`) on the private page; when the page
  doesn't show it, `/settings` ("(anonymous user #<id>)") once, then the id is kept across fetches.
* **Boards list** (`parse::private_leaderboards`): every `…/leaderboard/private/view/<id>` link in
  `<main>`; the name is the text of the link's parent with bracketed labels (`[View]`) removed, else the
  link text, else `leaderboard #<id>`. Duplicates are dropped.
* **Standings** (`parse::leaderboard_json`): ids and timestamps may be numbers or numeric strings,
  `name` may be null (shown as "(anonymous user #id)"), `last_star_ts` 0 = none; stars per day are
  counted from `completion_day_level`. HTML instead of JSON → `Rejected` (not a member) or
  `SessionExpired` (logged out). Year < 2015 or a non-numeric id → `NotFound`, a future year → `Locked`,
  all without a request.
* **Join** (`join_leaderboard(code)`): the code must look like `<digits>-<alphanumerics>` (else
  `Rejected`, no request); POST `/<latest>/leaderboard/private/join` with `code=<code>`, then the boards
  list is re-fetched and must contain the board `<digits>` (AoC board ids are the owner's id). If not,
  `Rejected` with the response's `<main>` text.
* The fixtures (`private_leaderboards.html`, `leaderboard.json`) are invented. The logged-in private
  page's markup was **not verified against the live site**; if it differs, only
  `parse::private_leaderboards` needs to change.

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
The result is a `SampleSet` whose samples say which parts they apply to (`expected` keys; `""` =
applies, answer unknown). A wrong expected answer is worse than none, so the rules are
conservative; `cargo xtask sample-survey` (below) measures them on real pages. Per article
(index 0 = part 1, index 1 = part 2), in document order:
1. **Answers** are emphasised codes outside `<pre>`: `<code><em>x</em></code>`, or
   `<em><code>x</code></em>` only when the emphasis holds nothing but the code (not "*row `44`*"
   or a highlighted question "*How many steps to reach `ZZZ`?*"). `<br>` in code is a newline.
2. **"Example" paragraphs**: a `<p>` containing "example" (case-insensitive) tags later `<pre>`
   blocks. It *introduces* an example unless it explains one already shown (`EXPLAINS_RE`: "this /
   the / that / these / each … example(s)", "example above", "same example").
3. **Inline candidates** (format B): `li` items, and `p`s, between a paragraph introducing
   examples and the next block, when that paragraph has no inline example code of its own
   (otherwise the list explains that example):
   * inputs = the first non-emphasised `code` (after a lead-in of at most 60 chars) plus the
     codes joined to it by "and", ",", "or" (`` `(())` and `()()` both … ``); later codes such as
     `2*6 + 2*12 = 52` are intermediate values, not inputs;
   * answer = the item's **last** emphasised code after the inputs. A numeric input with another
     plain number before the answer is a parameter (F), and is skipped;
   * pages without any emphasised answer (2015-style) instead take a plain integer `code` after
     the inputs, in a list right after the introducing paragraph, only if all such integers agree
     or the last follows "total"; not when the item says "becomes" or the inputs are followed by
     "means" / "is" / "are" (definitions and per-item counts).
4. **Pairing blocks** (formats A, C, D): a `<pre><code>` after an "example" paragraph starts a
   sample and collects the answers after it. The next block starts a new sample only if an
   introducing paragraph came since the last block **and** the current sample has an answer, or
   that paragraph announces another one ("another", "larger", "more", …) (C); otherwise it is a
   state dump of the current example and is dropped (D). Answers in a paragraph naming "the k-th
   example" go to the k-th block; answers in the paragraph introducing a block are that block's
   if nothing follows it. A sample's answer is its last ordinal answer, else its last following
   answer, else its last introducing one. With exactly one block sample, no inline samples and no
   answer, the answer is the article's last emphasised code (A, as before).
5. **Part 1**: every candidate, in order; with none, the article's first `<pre><code>` (with the
   last emphasised code as answer). Inline candidates with several inputs give one sample each;
   identical inputs are merged (`input_hash`).
6. **Part 2**: blocks whose "example" paragraph refers back ("above", "same", "previous",
   "earlier", "before") are not its own; one identical to a part 1 sample gives that sample its
   part 2 answer. Own candidates add part 2 to the sample with the same input or become
   part-2-only samples. With neither, one answer per `li` (2+ items, no more than there are
   samples) pairs them in order with the samples; otherwise the article's last answer goes to the
   sample only if there is exactly one. Nothing else is copied between parts.
7. The input text comes from the HTML parser, so `&lt;`, `&gt;` and `&amp;` are decoded. A
   trailing newline is kept, and one is added if the block lacks it.

`cargo xtask sample-survey [--fetch YEARS] [--cache DIR] [--verbose]` runs the extractor over
every cached `description.html` (the per-user cache by default) and prints each day's samples and
totals; `--fetch 2015..2025` first fills in missing pages through `description()` (configured
session and User-Agent, at least 2 s between requests).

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
    skipping a "see above" block, entity decoding, trailing newline, `<pre>` ems ignored; inline
    `li` examples ("`a` and `b` both …", last emphasised answer, 2015-style plain numbers, rules
    lists and verdicts skipped), several blocks each with its answer plus part 2 answers paired in
    order, state dumps dropped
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
  Arithmetic", "Fence Posts", "Bell Ropes", "Frog Hops", "Lantern Grid") that mimic AoC's page
  structure. Real AoC text is copyrighted;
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
