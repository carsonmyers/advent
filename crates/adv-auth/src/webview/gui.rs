//! The tao/wry window. Not unit-testable (needs a display); the pure parts live in `webview.rs`.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::time::Instant;

use tao::dpi::LogicalSize;
use tao::event::{Event, StartCause, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoop, EventLoopBuilder};
use tao::platform::run_return::EventLoopExtRunReturn;
use tao::window::{Window, WindowBuilder};
use wry::{PageLoadEvent, WebContext, WebView, WebViewBuilder};

use super::{POLL_INTERVAL, WebviewLogin, is_done_url, select_cookie};
use crate::AuthError;

/// Sent from wry's callbacks (which can't touch the `WebView`) to the event loop.
#[derive(Debug)]
enum UserEvent {
    Navigated(String),
}

pub(super) fn capture_cookie(opts: &WebviewLogin<'_>) -> Result<String, AuthError> {
    let mut event_loop = build_event_loop()?;

    let window = WindowBuilder::new()
        .with_title(opts.title)
        .with_inner_size(LogicalSize::new(900.0, 750.0))
        .build(&event_loop)
        .map_err(|e| AuthError::Validation(format!("could not open the login window: {e}")))?;

    let mut context = WebContext::new(data_dir());
    let nav_proxy = event_loop.create_proxy();
    let load_proxy = event_loop.create_proxy();
    let builder = WebViewBuilder::new_with_web_context(&mut context)
        .with_url(opts.login_url)
        // Nothing persists between runs: no stale session, no remembered third-party logins.
        .with_incognito(true)
        .with_navigation_handler(move |url| {
            let _ = nav_proxy.send_event(UserEvent::Navigated(url));
            true
        })
        .with_on_page_load_handler(move |event, url| {
            if matches!(event, PageLoadEvent::Finished) {
                let _ = load_proxy.send_event(UserEvent::Navigated(url));
            }
        });
    let webview = build_webview(builder, &window)?;

    let mut result: Option<Result<String, AuthError>> = None;
    let mut next_poll = Instant::now() + POLL_INTERVAL;
    event_loop.run_return(|event, _, control_flow| {
        *control_flow = ControlFlow::WaitUntil(next_poll);
        let check = match event {
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => {
                result = Some(Err(AuthError::Cancelled));
                *control_flow = ControlFlow::Exit;
                return;
            }
            Event::UserEvent(UserEvent::Navigated(url)) => is_done_url(&url, opts.done_url_prefix),
            Event::NewEvents(StartCause::ResumeTimeReached { .. }) => {
                // Fallback poll in case the callbacks missed the final redirect.
                next_poll = Instant::now() + POLL_INTERVAL;
                *control_flow = ControlFlow::WaitUntil(next_poll);
                webview.url().is_ok_and(|u| is_done_url(&u, opts.done_url_prefix))
            }
            _ => false,
        };
        if check && let Some(token) = try_capture(&webview, opts) {
            result = Some(Ok(token));
            *control_flow = ControlFlow::Exit;
        }
    });

    // Close the window before returning (run_return leaves it alive).
    drop(webview);
    drop(window);
    result.unwrap_or(Err(AuthError::Cancelled))
}

/// Read the whole cookie store (includes httpOnly cookies) and pick ours. Never logs values.
fn try_capture(webview: &WebView, opts: &WebviewLogin<'_>) -> Option<String> {
    match webview.cookies() {
        Ok(cookies) => select_cookie(
            cookies.iter().map(|c| (c.name(), c.domain(), c.value())),
            opts.cookie_name,
            opts.cookie_domain,
        ),
        Err(e) => {
            tracing::debug!(error = %e, "reading webview cookies failed; will retry");
            None
        }
    }
}

fn build_event_loop() -> Result<EventLoop<UserEvent>, AuthError> {
    let mut builder = EventLoopBuilder::<UserEvent>::with_user_event();
    #[cfg(target_os = "windows")]
    {
        use tao::platform::windows::EventLoopBuilderExtWindows;
        builder.with_any_thread(true);
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        use tao::platform::unix::EventLoopBuilderExtUnix;
        builder.with_any_thread(true);
    }
    // tao panics (rather than erroring) off the main thread on macOS, when no display is
    // available on Linux, or on a second event loop; turn that into an error.
    catch_unwind(AssertUnwindSafe(|| builder.build())).map_err(|_| {
        AuthError::Validation(
            "could not start the browser login window (it must run on the main thread, once \
             per process, with a display available); use the paste flow instead"
                .into(),
        )
    })
}

fn build_webview(builder: WebViewBuilder<'_>, window: &Window) -> Result<WebView, AuthError> {
    #[cfg(any(target_os = "windows", target_os = "macos"))]
    let webview = builder.build(window);
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let webview = {
        use tao::platform::unix::WindowExtUnix;
        use wry::WebViewBuilderExtUnix;
        match window.default_vbox() {
            Some(vbox) => builder.build_gtk(vbox),
            None => {
                return Err(AuthError::Validation("could not embed the webview in the login window".into()));
            }
        }
    };
    webview.map_err(|e| {
        let hint =
            if cfg!(target_os = "windows") { " (is the Microsoft Edge WebView2 Runtime installed?)" } else { "" };
        AuthError::Validation(format!("could not create the webview: {e}{hint}"))
    })
}

/// WebView2 needs a writable user-data folder even in private mode; wry's default is next to the
/// executable. Use `<cache dir>/adv/webview` instead (ignored by the other backends in incognito).
fn data_dir() -> Option<PathBuf> {
    let base = directories::BaseDirs::new().map(|d| d.cache_dir().to_path_buf()).unwrap_or_else(std::env::temp_dir);
    Some(base.join("adv").join("webview"))
}
