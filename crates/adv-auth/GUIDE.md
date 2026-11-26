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
