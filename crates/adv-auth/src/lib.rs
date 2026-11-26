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
        f.debug_struct("Credential")
            .field("token", &"<redacted>")
            .field("source", &self.source)
            .finish()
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
    fn save(
        &self,
        service: &str,
        token: &str,
        target: &SaveTarget,
    ) -> Result<CredentialSource, AuthError>;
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

/// Keyring service name shared by all adv credentials (the keyring "user" is the service id).
pub const KEYRING_SERVICE: &str = "adv";

/// `ADV_<SERVICE>_SESSION`, with the service id upper-cased and every non-alphanumeric char
/// replaced by `_` (e.g. `"aoc"` → `ADV_AOC_SESSION`).
pub fn env_var_name(service: &str) -> String {
    format!("ADV_{}_SESSION", env_component(service))
}

/// `ADV_<SERVICE>_SESSION_FILE` (see [`env_var_name`]).
pub fn file_env_var_name(service: &str) -> String {
    format!("ADV_{}_SESSION_FILE", env_component(service))
}

fn env_component(service: &str) -> String {
    service
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_uppercase()
            } else {
                '_'
            }
        })
        .collect()
}

/// Reads a non-empty env var (empty / non-UTF-8 counts as unset).
fn env_nonempty(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.trim().is_empty())
}

impl CredentialStore for DefaultStore {
    fn load(&self, service: &str) -> Result<Option<Credential>, AuthError> {
        // 1. env var
        let var = env_var_name(service);
        if let Some(raw) = env_nonempty(&var) {
            let token = normalize_token(&raw);
            if !token.is_empty() {
                tracing::debug!(service, source = %var, "credential loaded from env");
                return Ok(Some(Credential {
                    token,
                    source: CredentialSource::Env(var),
                }));
            }
        }

        // 2. token file
        let path = self.token_file(service);
        match std::fs::read_to_string(&path) {
            Ok(contents) => {
                let token = normalize_token(&contents);
                if !token.is_empty() {
                    tracing::debug!(service, path = %path.display(), "credential loaded from file");
                    return Ok(Some(Credential {
                        token,
                        source: CredentialSource::File(path),
                    }));
                }
                tracing::debug!(service, path = %path.display(), "token file is empty; ignoring");
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                tracing::debug!(service, path = %path.display(), "no token file");
            }
            Err(e) => return Err(AuthError::Io(e)),
        }

        // 3. keyring
        if self.no_keyring {
            return Ok(None);
        }
        let entry = match keyring_entry(service) {
            Ok(e) => e,
            Err(e) => {
                tracing::debug!(service, error = %e, "keyring unavailable; treating as not found");
                return Ok(None);
            }
        };
        match entry.get_password() {
            Ok(raw) => {
                let token = normalize_token(&raw);
                if token.is_empty() {
                    return Ok(None);
                }
                tracing::debug!(service, "credential loaded from keyring");
                Ok(Some(Credential {
                    token,
                    source: CredentialSource::Keyring,
                }))
            }
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => {
                tracing::debug!(service, error = %keyring_msg(&e), "keyring read failed; treating as not found");
                Ok(None)
            }
        }
    }

    fn save(
        &self,
        service: &str,
        token: &str,
        target: &SaveTarget,
    ) -> Result<CredentialSource, AuthError> {
        let token = normalize_token(token);
        if token.is_empty() {
            return Err(AuthError::Validation("token is empty".into()));
        }
        match target {
            SaveTarget::Keyring => {
                if self.no_keyring {
                    return Err(AuthError::Keyring("keyring access is disabled".into()));
                }
                let entry =
                    keyring_entry(service).map_err(|e| AuthError::Keyring(keyring_msg(&e)))?;
                entry
                    .set_password(&token)
                    .map_err(|e| AuthError::Keyring(keyring_msg(&e)))?;
                tracing::debug!(service, "credential saved to keyring");
                Ok(CredentialSource::Keyring)
            }
            SaveTarget::File(path) => {
                let path = path.clone().unwrap_or_else(|| self.token_file(service));
                write_token_file(&path, &token)?;
                tracing::debug!(service, path = %path.display(), "credential saved to file");
                Ok(CredentialSource::File(path))
            }
        }
    }

    fn clear(&self, service: &str) -> Result<(), AuthError> {
        let mut paths = vec![self.token_file(service)];
        let default = self.default_file(service);
        if !paths.contains(&default) {
            paths.push(default);
        }
        for path in paths {
            match std::fs::remove_file(&path) {
                Ok(()) => tracing::debug!(service, path = %path.display(), "token file removed"),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(AuthError::Io(e)),
            }
        }
        if self.no_keyring {
            return Ok(());
        }
        let entry = match keyring_entry(service) {
            Ok(e) => e,
            Err(e) => {
                tracing::debug!(service, error = %e, "keyring unavailable; nothing to clear");
                return Ok(());
            }
        };
        match entry.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(AuthError::Keyring(keyring_msg(&e))),
        }
    }
}

impl DefaultStore {
    /// Default token file path for a service: `<config dir>/adv/<service>-session`.
    ///
    /// `<config dir>` is [`DefaultStore::config_dir`] if set, else the platform user config dir
    /// from [`directories::BaseDirs::config_dir`] (Windows `%APPDATA%`, i.e.
    /// `C:\Users\<u>\AppData\Roaming`; macOS `~/Library/Application Support`; Linux
    /// `$XDG_CONFIG_HOME` or `~/.config`). If no home directory can be determined, the current
    /// directory is used. Ignores `ADV_<SERVICE>_SESSION_FILE`; see [`DefaultStore::token_file`].
    pub fn default_file(&self, service: &str) -> PathBuf {
        let base = match &self.config_dir {
            Some(dir) => dir.clone(),
            None => directories::BaseDirs::new()
                .map(|b| b.config_dir().to_path_buf())
                .unwrap_or_else(|| PathBuf::from(".")),
        };
        base.join("adv").join(format!("{service}-session"))
    }

    /// The token file actually used by `load`/`save(File(None))`/`clear`:
    /// `ADV_<SERVICE>_SESSION_FILE` if set and non-empty, else [`DefaultStore::default_file`].
    pub fn token_file(&self, service: &str) -> PathBuf {
        match std::env::var_os(file_env_var_name(service)) {
            Some(p) if !p.is_empty() => PathBuf::from(p),
            _ => self.default_file(service),
        }
    }
}

fn keyring_entry(service: &str) -> keyring::Result<keyring::Entry> {
    keyring::Entry::new(KEYRING_SERVICE, service)
}

/// Error text for keyring errors that never includes secret bytes.
fn keyring_msg(e: &keyring::Error) -> String {
    match e {
        keyring::Error::BadEncoding(_) => "stored secret is not valid UTF-8".into(),
        keyring::Error::BadDataFormat(..) => "stored secret is malformed".into(),
        keyring::Error::Ambiguous(items) => format!("{} matching keyring entries", items.len()),
        other => other.to_string(),
    }
}

/// Write `token` + newline to `path`, creating parent dirs; 0600 on Unix.
fn write_token_file(path: &std::path::Path, token: &str) -> Result<(), AuthError> {
    use std::io::Write;
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent)?;
    }
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut f = opts.open(path)?;
    // `mode` only applies on creation; tighten pre-existing files too.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        f.set_permissions(std::fs::Permissions::from_mode(0o600))?;
    }
    f.write_all(token.as_bytes())?;
    f.write_all(b"\n")?;
    f.flush()?;
    Ok(())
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

/// Terminal side of the paste flow, injectable so the flow can be tested (and reused by other
/// front ends). [`TerminalIo`] is the real implementation used by [`login_paste`].
#[async_trait::async_trait]
pub trait PromptIo: Send {
    /// Show informational text to the user (terminal: stderr).
    fn message(&mut self, text: &str) -> std::io::Result<()>;
    /// Open `url` in the user's browser.
    fn open_url(&mut self, url: &str) -> std::io::Result<()>;
    /// Prompt and read one line of secret input without echoing it.
    async fn read_secret(&mut self, prompt: &str) -> std::io::Result<String>;
}

/// Real terminal: messages to stderr, browser via the `open` crate, hidden input via
/// `rpassword` (run on tokio's blocking pool, so a tokio runtime must be current).
#[derive(Debug, Default, Clone, Copy)]
pub struct TerminalIo;

#[async_trait::async_trait]
impl PromptIo for TerminalIo {
    fn message(&mut self, text: &str) -> std::io::Result<()> {
        use std::io::Write;
        let mut err = std::io::stderr().lock();
        writeln!(err, "{text}")?;
        err.flush()
    }

    fn open_url(&mut self, url: &str) -> std::io::Result<()> {
        open::that_detached(url)
    }

    async fn read_secret(&mut self, prompt: &str) -> std::io::Result<String> {
        let prompt = prompt.to_owned();
        tokio::task::spawn_blocking(move || rpassword::prompt_password(prompt))
            .await
            .map_err(std::io::Error::other)?
    }
}

/// Paste-flow login for terminals: optionally open the browser, print instructions for copying
/// the cookie from DevTools to stderr, read the token with hidden input, validate, save.
/// Returns the user name if known. **WP 1c.**
///
/// Uses [`TerminalIo`]; must be called from within a tokio runtime (the blocking read runs on
/// `spawn_blocking`). Empty input or EOF → [`AuthError::Cancelled`].
pub async fn login_paste(
    store: &dyn CredentialStore,
    validator: &dyn TokenValidator,
    opts: LoginOptions<'_>,
) -> Result<Option<String>, AuthError> {
    login_paste_with(&mut TerminalIo, store, validator, opts).await
}

/// [`login_paste`] with injectable IO.
pub async fn login_paste_with(
    io: &mut dyn PromptIo,
    store: &dyn CredentialStore,
    validator: &dyn TokenValidator,
    opts: LoginOptions<'_>,
) -> Result<Option<String>, AuthError> {
    if opts.open_browser {
        match io.open_url(opts.login_url) {
            Ok(()) => io.message(&format!("Opened {} in your browser.", opts.login_url))?,
            Err(e) => {
                tracing::debug!(error = %e, "failed to open browser");
                io.message(&format!(
                    "Could not open a browser ({e}); visit {} manually.",
                    opts.login_url
                ))?;
            }
        }
    } else {
        io.message(&format!("Log in at {}", opts.login_url))?;
    }
    io.message(&manual_instructions(opts.service))?;

    let raw = match io.read_secret("Session token (input hidden): ").await {
        Ok(raw) => raw,
        Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => {
            return Err(AuthError::Cancelled);
        }
        Err(e) => return Err(AuthError::Io(e)),
    };
    let token = normalize_token(&raw);
    if token.is_empty() {
        return Err(AuthError::Cancelled);
    }
    login_with_token(store, validator, opts.service, &token, &opts.target).await
}

/// Validate + save a token obtained elsewhere (TUI/GUI text field, webview). **WP 1c.**
///
/// The token is normalized first. An empty token → `Validation`. `Err(Invalid)` from the
/// validator is returned as-is; other validator errors (e.g. network) pass through unchanged so
/// callers can tell "rejected" from "couldn't check". Nothing is saved unless validation passes.
pub async fn login_with_token(
    store: &dyn CredentialStore,
    validator: &dyn TokenValidator,
    service: &str,
    token: &str,
    target: &SaveTarget,
) -> Result<Option<String>, AuthError> {
    let token = normalize_token(token);
    if token.is_empty() {
        return Err(AuthError::Validation("token is empty".into()));
    }
    let user = validator.validate(&token).await?;
    let source = store.save(service, &token, target)?;
    tracing::info!(service, user = ?user, source = ?source, "logged in");
    Ok(user)
}

/// Load the current credential and (optionally) validate it, for `adv auth status`.
pub async fn auth_status(
    store: &dyn CredentialStore,
    validator: Option<&dyn TokenValidator>,
    service: &str,
) -> Result<AuthStatus, AuthError> {
    let Some(cred) = store.load(service)? else {
        return Ok(AuthStatus {
            source: None,
            validated: None,
        });
    };
    let validated = match validator {
        Some(v) => Some(v.validate(&cred.token).await.map_err(|e| e.to_string())),
        None => None,
    };
    Ok(AuthStatus {
        source: Some(cred.source),
        validated,
    })
}

/// Strip whitespace and an optional `session=` prefix. **WP 1c.**
///
/// Also tolerates a trailing `;` (as when copied from a `Cookie:` header). The prefix match is
/// ASCII case-insensitive.
pub fn normalize_token(raw: &str) -> String {
    let mut t = raw.trim();
    if t.len() >= 8 && t.is_char_boundary(8) && t[..8].eq_ignore_ascii_case("session=") {
        t = t[8..].trim_start();
    }
    t.trim_end_matches(';').trim().to_owned()
}

/// Instruction text for manually copying the cookie (shared by CLI/TUI/GUI). **WP 1c.**
pub fn manual_instructions(service: &str) -> String {
    let env = env_var_name(service);
    let file_env = file_env_var_name(service);
    let path = DefaultStore::default().default_file(service);
    let steps = match service {
        "aoc" => "To log in to Advent of Code:\n\
             \x20 1. Log in at https://adventofcode.com in your browser.\n\
             \x20 2. Open DevTools (F12) -> Application (Chrome/Edge) or Storage (Firefox)\n\
             \x20    -> Cookies -> https://adventofcode.com.\n\
             \x20 3. Copy the value of the `session` cookie.\n\
             \x20 4. Paste it here (input is hidden) and press Enter."
            .to_owned(),
        other => format!(
            "To log in to {other}:\n\
             \x20 1. Log in on the provider's website in your browser.\n\
             \x20 2. Open DevTools (F12) -> Application/Storage -> Cookies.\n\
             \x20 3. Copy the value of the session cookie.\n\
             \x20 4. Paste it here (input is hidden) and press Enter."
        ),
    };
    format!(
        "{steps}\n\nAlternatively, set the {env} environment variable, or save the token in\n\
         \x20 {}\n(or in the file named by {file_env}).",
        path.display()
    )
}

#[cfg(test)]
mod tests;
