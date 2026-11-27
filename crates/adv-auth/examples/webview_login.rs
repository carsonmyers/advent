//! Manual test for the embedded-browser login (feature `webview-login`).
//!
//! ```text
//! cargo run -p adv-auth --features webview-login --example webview_login
//! ```
//!
//! Opens the Advent of Code login window. After you sign in, prints only the captured cookie's
//! length and domain (never the value). Nothing is saved.

use adv_auth::webview::{AOC_WEBVIEW, capture_cookie};

fn main() {
    match capture_cookie(&AOC_WEBVIEW) {
        Ok(token) => println!(
            "captured `{}` cookie for {}: {} chars",
            AOC_WEBVIEW.cookie_name,
            AOC_WEBVIEW.cookie_domain,
            token.len()
        ),
        Err(e) => {
            eprintln!("browser login failed: {e}");
            std::process::exit(1);
        }
    }
}
