# adv-auth — guide
**Purpose / where it fits:** obtains, stores and clears provider session tokens (the AoC
`session` cookie). It knows nothing about HTTP: `adv-provider` implements
[`TokenValidator`](src/lib.rs) and the apps (`adv` CLI/TUI, `adv-gui`) drive the login flows.

## Module map
| file | key items |
|---|---|
| [src/lib.rs](src/lib.rs) | `CredentialStore` trait, `DefaultStore` (env → file → keyring), `default_file` / `token_file`, `env_var_name` / `file_env_var_name`, `KEYRING_SERVICE`, `PromptIo` + `TerminalIo`, `login_paste` / `login_paste_with`, `login_with_token`, `auth_status`, `normalize_token`, `manual_instructions` |
| [src/tests.rs](src/tests.rs) | unit tests (no network, no real keyring) |
| [src/webview.rs](src/webview.rs) | feature `webview-login`, WP 4c (not implemented here) |

## Credential resolution (`DefaultStore::load`)
1. `ADV_<SERVICE>_SESSION` (service upper-cased, non-alphanumerics → `_`). Empty = unset.
2. Token file `DefaultStore::token_file(service)`: `ADV_<SERVICE>_SESSION_FILE` if set, else
   `default_file(service)` = `<config dir>/adv/<service>-session`. `<config dir>` is
   `DefaultStore::config_dir` if set (tests), else `directories::BaseDirs::config_dir()`
   (Windows `%APPDATA%`, macOS `~/Library/Application Support`, Linux `$XDG_CONFIG_HOME` or
   `~/.config`). `BaseDirs` rather than `ProjectDirs` so the path matches the documented
   `<config dir>/adv/...` on every OS (`ProjectDirs` adds `\config` on Windows). A missing or
   empty file falls through; if `..._SESSION_FILE` is set, the default path is **not** consulted.
3. OS keyring via `keyring` 4.x (`v1` default feature: Windows Credential Manager, macOS
   Keychain, Linux Secret Service over zbus), service `"adv"`, user = service id. Skipped if
   `no_keyring`. Any keyring error (no store, locked, …) is logged at `debug` and treated as
   "not found".

All values pass through `normalize_token` (trim, optional case-insensitive `session=` prefix,
trailing `;`).

`save` normalizes, rejects empty tokens (`Validation`) and returns where it wrote:
`SaveTarget::File(None)` → `token_file` (so it honours `..._SESSION_FILE`), `File(Some(p))` → `p`.
Files are written as `token\n`, parents are created, and on Unix the mode is 0600 (also applied
to pre-existing files). `Keyring` with `no_keyring` or an unavailable keyring → `AuthError::Keyring`.
`clear` removes `token_file`, `default_file` (if different) and the keyring entry; absence is
success, an unavailable keyring counts as absent.

## Data flow & concurrency model
- Store operations are synchronous (small file / keyring calls).
- `login_with_token`: normalize → `validator.validate` → `store.save` → user. Nothing is saved
  unless validation passes. `Err(Invalid)` is returned as-is; other validator errors (e.g.
  `Validation("network …")`) pass through so callers can distinguish "rejected" from "couldn't check".
- `login_paste` = `login_paste_with(&mut TerminalIo, …)`: open the browser (failure → message
  with the URL), print `manual_instructions` to stderr, read hidden input, empty/EOF →
  `Cancelled`, then `login_with_token`. `TerminalIo::read_secret` runs `rpassword` on
  `tokio::task::spawn_blocking`, so **a tokio runtime must be current** (it does not block a
  runtime worker).
- Tokens never appear in `Debug` (`Credential` is redacted), in tracing events, or in error
  messages (keyring errors carrying secret bytes are mapped to fixed text).

## Extension points
- New provider: nothing to add here; use its service id (e.g. `"ec"`). `manual_instructions`
  has AoC-specific steps and a generic fallback; add a match arm for provider-specific text.
- New front end (TUI/GUI): either collect the token yourself and call `login_with_token`, or
  implement `PromptIo` and call `login_paste_with`.
- Status: `auth_status(store, Some(validator), service)` builds `AuthStatus`.

## Testing
`cargo test -p adv-auth` — 23 tests, all with `no_keyring: true` and a tempdir `config_dir`.
Covered: normalization, env-var names, default path, Debug redaction, instruction text, env >
file precedence, empty env fallthrough, `..._SESSION_FILE` override (load/save/clear),
save/load/clear round-trip, 0600 mode (Unix only), explicit file target with parent creation,
keyring-disabled behaviour, `login_with_token` valid/invalid/network-error/empty, paste flow via
a fake `PromptIo` (happy path, no browser, browser failure, empty input, EOF, invalid token),
`auth_status`. Env-mutating tests are serialized by a static tokio `Mutex` (held across
`.await`; sync tests use `blocking_lock`).

## Known limitations / TODO
- The real keyring and `TerminalIo` are not exercised by tests (no keyring / TTY in CI).
- `TerminalIo::read_secret` panics outside a tokio runtime (`spawn_blocking`).
- If no home directory can be determined, `default_file` falls back to `./adv/<service>-session`.
- Windows: token files get default ACLs (user profile dir), no explicit ACL tightening.
- Env vars can't be cleared by `clear`; callers should report `CredentialSource::Env` in status.

## Browser login (feature `webview-login`, WP 4c)
Code: [src/webview.rs](src/webview.rs) holds the public API and pure helpers,
[src/webview/gui.rs](src/webview/gui.rs) the tao/wry window, and
[examples/webview_login.rs](examples/webview_login.rs) a manual test.

| item | what |
|---|---|
| `WebviewLogin` | login URL, done-URL prefix, cookie domain/name, window title |
| `AOC_WEBVIEW` | AoC preset: `/auth/login` → any non-`/auth/` page on `https://adventofcode.com/`, cookie `session` |
| `capture_cookie(&opts)` | blocks while a ~900×750 window is open; returns the cookie value, or `Err(Cancelled)` if the window is closed |
| `login_browser_blocking(store, validator, service, target, &opts)` | `capture_cookie` + `login_with_token` on a private current-thread tokio runtime |
| `is_done_url`, `cookie_domain_matches`, `select_cookie` | pure helpers (unit tested) |

**Flow.**
1. A tao event loop is built (`EventLoopBuilder`, with `with_any_thread(true)` on Windows/Linux), then a window, then a wry `WebView` in incognito mode at `login_url`.
2. The navigation handler and the page-load (`Finished`) handler pass URLs to the loop through an `EventLoopProxy`. As a fallback, a 1 s `WaitUntil` timer also checks `webview.url()`.
3. When the URL passes `is_done_url`, the loop reads `WebView::cookies()`, the full native cookie store.
4. `select_cookie` picks the first non-empty cookie with the right name whose domain equals `cookie_domain` (a leading `.` and case are ignored).
5. On success the loop exits through `run_return`. The webview and window are dropped, which closes the window, and the value is returned.

Cookie values are never logged or printed.

**httpOnly.** The cookies come from the native store, not `document.cookie`, so httpOnly cookies
are included on every desktop backend. All go through wry 0.58 `WebView::cookies`:
- WebView2: `ICoreWebView2CookieManager::GetCookies`
- WKWebView: `WKHTTPCookieStore::getAllCookies`
- WebKitGTK: `WebKitCookieManager`

**Threading (important for the CLI).** Call it from the process main thread, outside any tokio
runtime:
```rust
// in main(), before building the tokio runtime (or from a plain fn main):
if browser {
    let user = adv_auth::webview::login_browser_blocking(
        &store, &validator, "aoc", &target, &adv_auth::webview::AOC_WEBVIEW)?;
    // report `user`, exit
}
```
- macOS requires the main thread (AppKit), and tao panics otherwise. The panic is caught and
  returned as `AuthError::Validation`.
- Windows and Linux work on any thread (`with_any_thread`), but the main thread is preferred.
- If a tokio runtime is current, `login_browser_blocking` returns `AuthError::Validation`. It would
  otherwise panic in `block_on`. If the CLI uses `#[tokio::main]`, either branch before entering
  the runtime, or call `capture_cookie` on the main thread and then run
  `login_with_token(...).await` yourself.
- Use one event loop per process: don't call it twice in one run.

**Platforms.**
- **Windows** uses WebView2.
  - It needs the Edge WebView2 Runtime, which comes preinstalled on Windows 10/11.
  - The user-data folder is `<cache dir>/adv/webview` (`%LOCALAPPDATA%\adv\webview`), not wry's default next to the executable. In private mode nothing durable is kept there.
- **macOS** uses WKWebView with a non-persistent data store (incognito). It runs on the main thread only.
- **Linux/BSD** uses WebKitGTK via `WebViewBuilderExtUnix::build_gtk(window.default_vbox())`.
  - tao initializes GTK itself, so no extra crate deps are needed.
  - Building needs the system dev packages (`libwebkit2gtk-4.1-dev`, `libgtk-3-dev`, ...).
  - Running needs a display (X11 or Wayland).
- **Other targets:** `capture_cookie` returns
  `AuthError::Validation("browser login is not supported on this platform; use the paste flow")`.

**Privacy.** In incognito mode no session and no third-party (GitHub/Reddit) login persists
between runs. You sign in each time, but a stale or expired session can't be picked up by accident.

**Caveats.**
- Google sign-in usually refuses embedded webviews ("This browser or app may not be secure").
  GitHub and Reddit work; Twitter/X may vary. Users who sign in with Google should use the paste flow.
- It has only been compiled on Windows; the dev environment has no macOS or Linux toolchains. The
  non-Windows code follows wry's own `examples/cookies.rs`. Tests never run it against the real site.
- `is_done_url` treats any `/auth` path as "not done". This rule is built into the helper and can't
  be configured through `WebviewLogin`.

**Testing.**
- `cargo test -p adv-auth --features webview-login` covers URL matching, domain matching, cookie
  selection and the in-runtime guard.
- Manual test: `cargo run -p adv-auth --features webview-login --example webview_login`. It prints
  only the cookie length and domain.
