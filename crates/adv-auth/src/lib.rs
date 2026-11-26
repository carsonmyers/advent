//! # adv-auth
//!
//! Obtaining and storing provider session tokens (AoC `session` cookie).
//!
//! Resolution order for [`CredentialStore::load`]:
//! 1. env var `ADV_<SERVICE>_SESSION` (e.g. `ADV_AOC_SESSION`)
//! 2. token file: `ADV_<SERVICE>_SESSION_FILE` if set, else `<config dir>/adv/<service>-session`
//! 3. OS keyring (service `"adv"`, user `<service>`)
//!
//! Token files contain the bare token; surrounding whitespace and an optional `session=` prefix
//! are stripped. **Types are contract (wave 0); implementation is WP 1c; `webview` is WP 4c.**
//!
//! This crate knows nothing about HTTP; validation is injected via [`TokenValidator`]
//! (implemented by `adv-provider`).

use std::path::PathBuf;

#[cfg(feature = "webview-login")]
pub mod webview;

/// Where a credential came from / goes to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CredentialSource {
    Env(String),
    File(PathBuf),
    Keyring,
}

#[derive(Clone, PartialEq, Eq)]
pub struct Credential {
    pub token: String,
    pub source: CredentialSource,
}

impl std::fmt::Debug for Credential {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Never print tokens.
        f.debug_struct("Credential").field("token", &"<redacted>").field("source", &self.source).finish()
    }
}

/// Where `save` writes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SaveTarget {
    Keyring,
    /// `None` = default token file path.
    File(Option<PathBuf>),
}

#[derive(Debug, thiserror::Error)]
pub enum AuthError {
    #[error("keyring: {0}")]
    Keyring(String),
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
    #[error("token rejected by provider")]
    Invalid,
    #[error("validation failed: {0}")]
    Validation(String),
    #[error("cancelled")]
    Cancelled,
}

/// Validates a token against the provider. Returns the logged-in user name (if known) on success,
/// `Err(AuthError::Invalid)` if the provider says it's logged out.
#[async_trait::async_trait]
pub trait TokenValidator: Send + Sync {
    async fn validate(&self, token: &str) -> Result<Option<String>, AuthError>;
}

/// Loads, saves and clears credentials for a service id like `"aoc"`.
pub trait CredentialStore: Send + Sync {
    fn load(&self, service: &str) -> Result<Option<Credential>, AuthError>;
    fn save(&self, service: &str, token: &str, target: &SaveTarget) -> Result<CredentialSource, AuthError>;
    /// Remove from file and keyring (env vars can't be cleared; reported by `status`).
    fn clear(&self, service: &str) -> Result<(), AuthError>;
}

/// The standard store (env → file → keyring). **WP 1c.**
#[derive(Debug, Clone, Default)]
pub struct DefaultStore {
    /// Override the config dir (tests). `None` = platform config dir.
    pub config_dir: Option<PathBuf>,
    /// Disable keyring access (tests/CI).
    pub no_keyring: bool,
}

impl CredentialStore for DefaultStore {
    fn load(&self, service: &str) -> Result<Option<Credential>, AuthError> {
        let _ = service;
        todo!("WP 1c: DefaultStore::load")
    }
    fn save(&self, service: &str, token: &str, target: &SaveTarget) -> Result<CredentialSource, AuthError> {
        let _ = (service, token, target);
        todo!("WP 1c: DefaultStore::save")
    }
    fn clear(&self, service: &str) -> Result<(), AuthError> {
        let _ = service;
        todo!("WP 1c: DefaultStore::clear")
    }
}

impl DefaultStore {
    /// Default token file path for a service. **WP 1c.**
    pub fn default_file(&self, service: &str) -> PathBuf {
        let _ = service;
        todo!("WP 1c: DefaultStore::default_file")
    }
}

/// Status report for `adv auth status`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthStatus {
    pub source: Option<CredentialSource>,
    /// `Some(Ok(user))` if validated, `Some(Err(msg))` if validation failed, `None` if not checked.
    pub validated: Option<Result<Option<String>, String>>,
}

/// Instructions + prompt for the paste flow, abstracted so CLI and TUI can drive it.
pub struct LoginOptions<'a> {
    pub service: &'a str,
    /// URL opened in the browser (AoC: `https://adventofcode.com/auth/login`).
    pub login_url: &'a str,
    pub open_browser: bool,
    pub target: SaveTarget,
}

/// Paste-flow login for terminals: optionally open the browser, print instructions for copying
/// the cookie from DevTools to stderr, read the token with hidden input, validate, save.
/// Returns the user name if known. **WP 1c.**
pub async fn login_paste(
    store: &dyn CredentialStore,
    validator: &dyn TokenValidator,
    opts: LoginOptions<'_>,
) -> Result<Option<String>, AuthError> {
    let _ = (store, validator, opts);
    todo!("WP 1c: login_paste")
}

/// Validate + save a token obtained elsewhere (TUI/GUI text field, webview). **WP 1c.**
pub async fn login_with_token(
    store: &dyn CredentialStore,
    validator: &dyn TokenValidator,
    service: &str,
    token: &str,
    target: &SaveTarget,
) -> Result<Option<String>, AuthError> {
    let _ = (store, validator, service, token, target);
    todo!("WP 1c: login_with_token")
}

/// Strip whitespace and an optional `session=` prefix. **WP 1c.**
pub fn normalize_token(raw: &str) -> String {
    let _ = raw;
    todo!("WP 1c: normalize_token")
}

/// Instruction text for manually copying the cookie (shared by CLI/TUI/GUI). **WP 1c.**
pub fn manual_instructions(service: &str) -> String {
    let _ = service;
    todo!("WP 1c: manual_instructions")
}
