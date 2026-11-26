//! Embedded-browser login (feature `webview-login`). **WP 4c.**
//!
//! Opens a native webview at the provider login URL; when navigation lands on `done_url_prefix`
//! and the `cookie_name` cookie exists for `cookie_domain`, returns it and closes the window.
//! Must run on the main thread (tao event loop requirement on some platforms).

pub struct WebviewLogin<'a> {
    pub login_url: &'a str,
    pub done_url_prefix: &'a str,
    pub cookie_domain: &'a str,
    pub cookie_name: &'a str,
    pub title: &'a str,
}

/// Blocks until the cookie is captured or the window is closed (`Err(Cancelled)`). **WP 4c.**
pub fn capture_cookie(opts: &WebviewLogin<'_>) -> Result<String, crate::AuthError> {
    let _ = opts;
    todo!("WP 4c: webview::capture_cookie")
}
