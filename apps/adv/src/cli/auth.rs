//! `adv auth login|status|logout` (works without a project).

use super::style::{Tone, paint};
use super::{AuthAction, make_provider};
use adv_auth::{AuthError, CredentialSource, CredentialStore, DefaultStore, LoginOptions, SaveTarget, TokenValidator};
use adv_core::Project;
use adv_core::provider::ProviderError;
use adv_provider::aoc::AocProvider;
use std::sync::Arc;

pub const SERVICE: &str = "aoc";
pub const LOGIN_URL: &str = "https://adventofcode.com/auth/login";

/// Adapter: [`AocProvider::validate_token`] as an [`adv_auth::TokenValidator`].
pub struct AocValidator(pub Arc<AocProvider>);

#[async_trait::async_trait]
impl TokenValidator for AocValidator {
    async fn validate(&self, token: &str) -> Result<Option<String>, AuthError> {
        self.0.validate_token(token).await.map_err(map_validation_error)
    }
}

/// Logged-out responses mean "rejected"; anything else means "couldn't check".
pub fn map_validation_error(e: ProviderError) -> AuthError {
    match e {
        ProviderError::SessionExpired | ProviderError::NotAuthenticated => AuthError::Invalid,
        other => AuthError::Validation(other.to_string()),
    }
}

pub fn source_label(s: &CredentialSource) -> String {
    match s {
        CredentialSource::Env(v) => format!("environment variable {v}"),
        CredentialSource::File(p) => format!("token file {}", p.display()),
        CredentialSource::Keyring => "OS keyring".into(),
    }
}

pub fn run(action: AuthAction) -> anyhow::Result<()> {
    // A project is optional here: use its AoC config (User-Agent, base URL) when there is one.
    let cwd = std::env::current_dir()?;
    let (config, cache) = match Project::find(&cwd) {
        Ok(p) => (p.config.aoc.clone(), p.cache_dir()),
        Err(_) => (Default::default(), std::env::temp_dir().join("adv-cache")),
    };
    let provider = make_provider(config, cache);
    let validator = AocValidator(provider);
    let store = DefaultStore::default();
    let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build()?;
    match action {
        AuthAction::Login { browser, file } => {
            let target = match file {
                Some(p) => SaveTarget::File(p),
                None => SaveTarget::Keyring,
            };
            let result = if browser {
                login_browser(&store, &validator, &target, &rt)
            } else {
                let opts =
                    LoginOptions { service: SERVICE, login_url: LOGIN_URL, open_browser: true, target: target.clone() };
                rt.block_on(adv_auth::login_paste(&store, &validator, opts))
            };
            match result {
                Ok(user) => {
                    let who = user.map(|u| format!(" as {u}")).unwrap_or_default();
                    let wher = match &target {
                        SaveTarget::Keyring => "the OS keyring".to_string(),
                        SaveTarget::File(Some(p)) => p.display().to_string(),
                        SaveTarget::File(None) => store.token_file(SERVICE).display().to_string(),
                    };
                    println!("{} logged in{who}; token saved to {wher}.", paint(Tone::Good, "✓"));
                    Ok(())
                }
                Err(AuthError::Cancelled) => {
                    println!("Cancelled; nothing saved.");
                    Err(super::Exit(1).into())
                }
                Err(AuthError::Invalid) => {
                    anyhow::bail!("adventofcode.com did not accept that session token (nothing saved)")
                }
                Err(AuthError::Keyring(e)) => {
                    anyhow::bail!("could not use the OS keyring ({e}); try `adv auth login --file`")
                }
                Err(e) => Err(e.into()),
            }
        }
        AuthAction::Status => {
            let status = rt.block_on(adv_auth::auth_status(&store, Some(&validator), SERVICE))?;
            match (&status.source, &status.validated) {
                (None, _) => {
                    println!("Not logged in. Run `adv auth login`.");
                }
                (Some(src), v) => {
                    println!("Session token from {}.", source_label(src));
                    match v {
                        Some(Ok(user)) => println!(
                            "{} valid{}",
                            paint(Tone::Good, "✓"),
                            user.as_ref().map(|u| format!(", logged in as {u}")).unwrap_or_default()
                        ),
                        Some(Err(e)) => {
                            println!("{} not usable: {e}", paint(Tone::Bad, "✗"));
                            println!(
                                "{} run `adv auth login` to store a fresh session cookie",
                                paint(Tone::Info, "hint:")
                            );
                        }
                        None => {}
                    }
                }
            }
            Ok(())
        }
        AuthAction::Logout => {
            store.clear(SERVICE)?;
            println!("Removed the stored session token (file and keyring).");
            if let Ok(Some(c)) = store.load(SERVICE)
                && let CredentialSource::Env(v) = &c.source
            {
                println!("{} {v} is still set in your environment.", paint(Tone::Warn, "note:"));
            }
            Ok(())
        }
    }
}

/// `--browser`: the embedded webview login (cargo feature `webview-login`, on by default).
/// Runs on the calling (main) thread, outside `rt` — the webview's event loop requires that.
#[cfg(feature = "webview-login")]
fn login_browser(
    store: &DefaultStore,
    validator: &AocValidator,
    target: &SaveTarget,
    _rt: &tokio::runtime::Runtime,
) -> Result<Option<String>, AuthError> {
    println!(
        "Opening a login window for adventofcode.com. Sign in there (GitHub or Reddit work; Google usually refuses          embedded browsers); the window closes by itself once you are logged in."
    );
    adv_auth::webview::login_browser_blocking(store, validator, SERVICE, target, &adv_auth::webview::AOC_WEBVIEW)
}

#[cfg(not(feature = "webview-login"))]
fn login_browser(
    store: &DefaultStore,
    validator: &AocValidator,
    target: &SaveTarget,
    rt: &tokio::runtime::Runtime,
) -> Result<Option<String>, AuthError> {
    println!(
        "{} this build has no embedded browser login (cargo feature `webview-login`); using the paste flow.",
        paint(Tone::Warn, "note:")
    );
    let opts = LoginOptions { service: SERVICE, login_url: LOGIN_URL, open_browser: true, target: target.clone() };
    rt.block_on(adv_auth::login_paste(store, validator, opts))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validation_mapping() {
        assert!(matches!(map_validation_error(ProviderError::SessionExpired), AuthError::Invalid));
        assert!(matches!(map_validation_error(ProviderError::Network("x".into())), AuthError::Validation(_)));
    }
}
