//! Embedded-browser login (feature `webview-login`). **WP 4c.**
//!
//! Opens a native webview at the provider login URL; when navigation lands on `done_url_prefix`
//! and the `cookie_name` cookie exists for `cookie_domain`, returns it and closes the window.
//! Must run on the main thread (tao event loop requirement on some platforms).
//!
//! # Threading
//! Call [`capture_cookie`] / [`login_browser_blocking`] from the process **main thread**, and
//! **not** from inside a tokio runtime:
//! - macOS: tao (AppKit) refuses to create the event loop off the main thread. We catch that
//!   panic and return `AuthError::Validation`.
//! - Windows and Linux: we pass `with_any_thread(true)`, so other threads work too, but the main
//!   thread is still preferred.
//! - [`login_browser_blocking`] builds its own current-thread tokio runtime for validation, so it
//!   must not be called from async code. A CLI with `#[tokio::main]` should branch to it before
//!   entering the runtime, or run it from a plain `fn main`.
//! - Create at most one event loop per process (macOS/AppKit: one `NSApplication`). This is a
//!   one-shot login helper, not a reusable browser.
//!
//! # Cookie access
//! Cookies are read with wry's native cookie-store API (`WebView::cookies`), which on every
//! desktop backend includes httpOnly cookies: WebView2 `ICoreWebView2CookieManager::GetCookies`,
//! WKWebView `WKHTTPCookieStore::getAllCookies`, WebKitGTK `WebKitCookieManager`. No page script
//! is involved, so AoC's httpOnly `session` cookie is visible.
//!
//! The webview runs in incognito/private mode, so nothing (including the session cookie or
//! third-party logins) is persisted between runs. On Windows WebView2 still needs a user-data
//! folder; we use `<cache dir>/adv/webview` rather than wry's default (next to the executable).

#[cfg(any(
    target_os = "windows",
    target_os = "macos",
    target_os = "linux",
    target_os = "dragonfly",
    target_os = "freebsd",
    target_os = "openbsd",
    target_os = "netbsd"
))]
mod gui;

use crate::{AuthError, CredentialStore, SaveTarget, TokenValidator};

pub struct WebviewLogin<'a> {
    pub login_url: &'a str,
    pub done_url_prefix: &'a str,
    pub cookie_domain: &'a str,
    pub cookie_name: &'a str,
    pub title: &'a str,
}

/// Advent of Code: log in at `/auth/login`, done once back on any non-`/auth/` AoC page, capture
/// the `session` cookie.
pub const AOC_WEBVIEW: WebviewLogin<'static> = WebviewLogin {
    login_url: "https://adventofcode.com/auth/login",
    done_url_prefix: "https://adventofcode.com/",
    cookie_domain: "adventofcode.com",
    cookie_name: "session",
    title: "adv: log in to Advent of Code",
};

/// How often the cookie store is polled as a fallback to the navigation callbacks.
pub const POLL_INTERVAL: std::time::Duration = std::time::Duration::from_secs(1);

/// Blocks until the cookie is captured or the window is closed (`Err(Cancelled)`). **WP 4c.**
///
/// See the module docs for the threading requirements. Never logs or prints the cookie value.
pub fn capture_cookie(opts: &WebviewLogin<'_>) -> Result<String, crate::AuthError> {
    #[cfg(any(
        target_os = "windows",
        target_os = "macos",
        target_os = "linux",
        target_os = "dragonfly",
        target_os = "freebsd",
        target_os = "openbsd",
        target_os = "netbsd"
    ))]
    {
        gui::capture_cookie(opts)
    }
    #[cfg(not(any(
        target_os = "windows",
        target_os = "macos",
        target_os = "linux",
        target_os = "dragonfly",
        target_os = "freebsd",
        target_os = "openbsd",
        target_os = "netbsd"
    )))]
    {
        let _ = opts;
        Err(AuthError::Validation("browser login is not supported on this platform; use the paste flow".into()))
    }
}

/// Open the login window, capture the cookie, then validate and save it with
/// [`crate::login_with_token`] on a temporary current-thread tokio runtime.
///
/// Returns the logged-in user name (if the validator knows it). Window closed →
/// `Err(Cancelled)`. Must be called from a sync context (main thread, no tokio runtime current);
/// inside a runtime it returns `AuthError::Validation` instead of panicking. The token is never
/// printed or logged.
pub fn login_browser_blocking(
    store: &dyn CredentialStore,
    validator: &dyn TokenValidator,
    service: &str,
    target: &SaveTarget,
    opts: &WebviewLogin<'_>,
) -> Result<Option<String>, AuthError> {
    if tokio::runtime::Handle::try_current().is_ok() {
        return Err(AuthError::Validation(
            "browser login must be started outside the async runtime (call it from main)".into(),
        ));
    }
    let token = capture_cookie(opts)?;
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build()?;
    rt.block_on(crate::login_with_token(store, validator, service, &token, target))
}

/// Whether `url` counts as "login finished": it starts with `done_prefix` and is not an auth page
/// (path `/auth` or below, e.g. `/auth/login`, `/auth/github/callback`). Pure; unit tested.
pub fn is_done_url(url: &str, done_prefix: &str) -> bool {
    if done_prefix.is_empty() || !url.starts_with(done_prefix) {
        return false;
    }
    !is_auth_path(url_path(url))
}

/// Path component of an absolute URL (`/` if absent), without query or fragment.
fn url_path(url: &str) -> &str {
    let after_scheme = url.find("://").map_or(url, |i| &url[i + 3..]);
    let path_start = after_scheme.find(['/', '?', '#']);
    let rest = match path_start {
        Some(i) => &after_scheme[i..],
        None => return "/",
    };
    let end = rest.find(['?', '#']).unwrap_or(rest.len());
    let path = &rest[..end];
    if path.is_empty() { "/" } else { path }
}

fn is_auth_path(path: &str) -> bool {
    let p = path.to_ascii_lowercase();
    p == "/auth" || p.starts_with("/auth/")
}

/// Whether a cookie's `Domain` attribute matches `wanted` (case-insensitive, a leading `.` on
/// either side ignored). Host-only cookies without a domain do not match.
pub fn cookie_domain_matches(cookie_domain: Option<&str>, wanted: &str) -> bool {
    let Some(d) = cookie_domain else { return false };
    let d = d.trim_start_matches('.');
    let w = wanted.trim_start_matches('.');
    !d.is_empty() && d.eq_ignore_ascii_case(w)
}

/// Pick the value of the first cookie named `name` (exact, case-sensitive) whose domain matches
/// `domain` and whose value is non-empty. Input items are `(name, domain, value)`. Pure.
pub fn select_cookie<'c, I>(cookies: I, name: &str, domain: &str) -> Option<String>
where
    I: IntoIterator<Item = (&'c str, Option<&'c str>, &'c str)>,
{
    cookies
        .into_iter()
        .find(|(n, d, v)| *n == name && cookie_domain_matches(*d, domain) && !v.trim().is_empty())
        .map(|(_, _, v)| v.trim().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    const P: &str = "https://adventofcode.com/";

    #[test]
    fn done_url_matching() {
        assert!(is_done_url("https://adventofcode.com/", P));
        assert!(is_done_url("https://adventofcode.com/2025", P));
        assert!(is_done_url("https://adventofcode.com/2025/day/1?x=1", P));
        assert!(is_done_url("https://adventofcode.com/authors", P));
        assert!(!is_done_url("https://adventofcode.com/auth/login", P));
        assert!(!is_done_url("https://adventofcode.com/auth/github/callback?code=x", P));
        assert!(!is_done_url("https://adventofcode.com/auth", P));
        assert!(!is_done_url("https://adventofcode.com/AUTH/login", P));
        assert!(!is_done_url("https://github.com/login/oauth/authorize", P));
        assert!(!is_done_url("http://adventofcode.com/", P));
        assert!(!is_done_url("https://adventofcode.com.evil.example/", P));
        assert!(!is_done_url("about:blank", P));
        assert!(!is_done_url("https://adventofcode.com/", ""));
    }

    #[test]
    fn url_path_extraction() {
        assert_eq!(url_path("https://a.com"), "/");
        assert_eq!(url_path("https://a.com?q"), "/");
        assert_eq!(url_path("https://a.com/x/y?q#f"), "/x/y");
        assert_eq!(url_path("https://a.com/auth#f"), "/auth");
    }

    #[test]
    fn aoc_preset() {
        assert!(!is_done_url(AOC_WEBVIEW.login_url, AOC_WEBVIEW.done_url_prefix));
        assert!(is_done_url("https://adventofcode.com/", AOC_WEBVIEW.done_url_prefix));
        assert_eq!(AOC_WEBVIEW.cookie_name, "session");
        assert_eq!(AOC_WEBVIEW.cookie_domain, "adventofcode.com");
    }

    #[test]
    fn domain_matching() {
        assert!(cookie_domain_matches(Some("adventofcode.com"), "adventofcode.com"));
        assert!(cookie_domain_matches(Some(".adventofcode.com"), "adventofcode.com"));
        assert!(cookie_domain_matches(Some("AdventOfCode.com"), ".adventofcode.com"));
        assert!(!cookie_domain_matches(Some("evil-adventofcode.com"), "adventofcode.com"));
        assert!(!cookie_domain_matches(Some("adventofcode.com.evil"), "adventofcode.com"));
        assert!(!cookie_domain_matches(Some("github.com"), "adventofcode.com"));
        assert!(!cookie_domain_matches(Some("."), "adventofcode.com"));
        assert!(!cookie_domain_matches(None, "adventofcode.com"));
    }

    #[test]
    fn cookie_selection() {
        let jar = [
            ("session", Some(".github.com"), "gh"),
            ("_ga", Some(".adventofcode.com"), "ga"),
            ("Session", Some("adventofcode.com"), "wrong-case"),
            ("session", Some(".adventofcode.com"), ""),
            ("session", Some(".adventofcode.com"), "abc123"),
            ("session", Some("adventofcode.com"), "later"),
        ];
        assert_eq!(select_cookie(jar, "session", "adventofcode.com").as_deref(), Some("abc123"));
        let bare = [("session", Some("adventofcode.com"), " tok\n")];
        assert_eq!(select_cookie(bare, "session", "adventofcode.com").as_deref(), Some("tok"));
        let none = [("session", Some("github.com"), "gh"), ("session", None, "x")];
        assert_eq!(select_cookie(none, "session", "adventofcode.com"), None);
    }

    #[test]
    fn blocking_login_refuses_inside_runtime() {
        struct NoStore;
        impl CredentialStore for NoStore {
            fn load(&self, _: &str) -> Result<Option<crate::Credential>, AuthError> {
                Ok(None)
            }
            fn save(&self, _: &str, _: &str, _: &SaveTarget) -> Result<crate::CredentialSource, AuthError> {
                panic!("must not save")
            }
            fn clear(&self, _: &str) -> Result<(), AuthError> {
                Ok(())
            }
        }
        struct NoValidator;
        #[async_trait::async_trait]
        impl TokenValidator for NoValidator {
            async fn validate(&self, _: &str) -> Result<Option<String>, AuthError> {
                panic!("must not validate")
            }
        }
        let rt = tokio::runtime::Builder::new_current_thread().build().unwrap();
        let err = rt.block_on(async {
            login_browser_blocking(&NoStore, &NoValidator, "aoc", &SaveTarget::Keyring, &AOC_WEBVIEW)
        });
        assert!(matches!(err, Err(AuthError::Validation(_))), "{err:?}");
    }
}
