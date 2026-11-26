//! Unit tests. No network, no real keyring (`no_keyring: true` + tempdir config dir).
//! Every test that touches `DefaultStore` holds `ENV_LOCK`, because `load`/`token_file` read
//! process env vars and some tests mutate them.

use super::*;
use std::sync::Mutex;

/// tokio Mutex so async tests can hold it across `.await`; sync tests use `blocking_lock`.
static ENV_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

fn lock() -> tokio::sync::MutexGuard<'static, ()> {
    ENV_LOCK.blocking_lock()
}

async fn alock() -> tokio::sync::MutexGuard<'static, ()> {
    ENV_LOCK.lock().await
}

/// Sets env vars for the guard's lifetime and removes them on drop.
struct EnvGuard(Vec<String>);
impl EnvGuard {
    fn set(pairs: &[(&str, &str)]) -> Self {
        for (k, v) in pairs {
            // SAFETY: all env access in this test binary is serialized by ENV_LOCK.
            unsafe { std::env::set_var(k, v) };
        }
        EnvGuard(pairs.iter().map(|(k, _)| k.to_string()).collect())
    }
}
impl Drop for EnvGuard {
    fn drop(&mut self) {
        for k in &self.0 {
            // SAFETY: see above.
            unsafe { std::env::remove_var(k) };
        }
    }
}

fn store(dir: &tempfile::TempDir) -> DefaultStore {
    DefaultStore {
        config_dir: Some(dir.path().to_path_buf()),
        no_keyring: true,
    }
}

const TOKEN: &str = "53616c7465645f5fdeadbeef";

// ---------- normalize / names ----------

#[test]
fn normalize_strips_whitespace_and_prefix() {
    assert_eq!(normalize_token("  abc \r\n"), "abc");
    assert_eq!(normalize_token("session=abc"), "abc");
    assert_eq!(normalize_token("SESSION= abc;\n"), "abc");
    assert_eq!(normalize_token("\tsession=abc123\r\n"), "abc123");
    assert_eq!(normalize_token(""), "");
    assert_eq!(normalize_token("   "), "");
    assert_eq!(normalize_token("session="), "");
    // non-ASCII doesn't panic on the prefix check
    assert_eq!(normalize_token("sessiöné"), "sessiöné");
}

#[test]
fn env_names() {
    assert_eq!(env_var_name("aoc"), "ADV_AOC_SESSION");
    assert_eq!(file_env_var_name("aoc"), "ADV_AOC_SESSION_FILE");
    assert_eq!(env_var_name("my-event"), "ADV_MY_EVENT_SESSION");
}

#[test]
fn default_file_uses_config_dir() {
    let _l = lock();
    let dir = tempfile::tempdir().unwrap();
    let s = store(&dir);
    assert_eq!(
        s.default_file("aoc"),
        dir.path().join("adv").join("aoc-session")
    );
    // platform default is <something>/adv/aoc-session
    let p = DefaultStore::default().default_file("aoc");
    assert!(p.ends_with(std::path::Path::new("adv").join("aoc-session")));
}

#[test]
fn credential_debug_redacts_token() {
    let c = Credential {
        token: TOKEN.into(),
        source: CredentialSource::Keyring,
    };
    let dbg = format!("{c:?}");
    assert!(!dbg.contains(TOKEN));
    assert!(dbg.contains("redacted"));
}

#[test]
fn instructions_mention_steps_and_alternatives() {
    let _l = lock();
    let text = manual_instructions("aoc");
    for needle in [
        "adventofcode.com",
        "F12",
        "Cookies",
        "session",
        "ADV_AOC_SESSION",
        "ADV_AOC_SESSION_FILE",
        "aoc-session",
    ] {
        assert!(text.contains(needle), "missing {needle:?} in:\n{text}");
    }
    let other = manual_instructions("ec");
    assert!(other.contains("ADV_EC_SESSION"));
}

// ---------- store ----------

#[test]
fn load_none_when_nothing_configured() {
    let _l = lock();
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(store(&dir).load("t_none").unwrap(), None);
}

#[test]
fn save_load_clear_roundtrip_default_file() {
    let _l = lock();
    let dir = tempfile::tempdir().unwrap();
    let s = store(&dir);
    let src = s
        .save(
            "t_rt",
            &format!("session={TOKEN}\n"),
            &SaveTarget::File(None),
        )
        .unwrap();
    let expected = dir.path().join("adv").join("t_rt-session");
    assert_eq!(src, CredentialSource::File(expected.clone()));
    assert_eq!(
        std::fs::read_to_string(&expected).unwrap(),
        format!("{TOKEN}\n")
    );

    let c = s.load("t_rt").unwrap().unwrap();
    assert_eq!(c.token, TOKEN);
    assert_eq!(c.source, CredentialSource::File(expected.clone()));

    s.clear("t_rt").unwrap();
    assert!(!expected.exists());
    assert_eq!(s.load("t_rt").unwrap(), None);
    // clearing again (absent) succeeds
    s.clear("t_rt").unwrap();
}

#[test]
fn save_to_explicit_file_creates_parents() {
    let _l = lock();
    let dir = tempfile::tempdir().unwrap();
    let s = store(&dir);
    let p = dir.path().join("deep").join("er").join("tok");
    let src = s
        .save("t_explicit", TOKEN, &SaveTarget::File(Some(p.clone())))
        .unwrap();
    assert_eq!(src, CredentialSource::File(p.clone()));
    assert_eq!(
        normalize_token(&std::fs::read_to_string(&p).unwrap()),
        TOKEN
    );
}

#[cfg(unix)]
#[test]
fn token_file_is_0600() {
    use std::os::unix::fs::PermissionsExt;
    let _l = lock();
    let dir = tempfile::tempdir().unwrap();
    let s = store(&dir);
    let CredentialSource::File(p) = s.save("t_perm", TOKEN, &SaveTarget::File(None)).unwrap()
    else {
        panic!()
    };
    let mode = std::fs::metadata(&p).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600);
}

#[test]
fn load_normalizes_file_contents() {
    let _l = lock();
    let dir = tempfile::tempdir().unwrap();
    let s = store(&dir);
    let p = s.default_file("t_norm");
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(&p, format!("  session={TOKEN}\r\n\r\n")).unwrap();
    assert_eq!(s.load("t_norm").unwrap().unwrap().token, TOKEN);
}

#[test]
fn empty_file_is_not_a_credential() {
    let _l = lock();
    let dir = tempfile::tempdir().unwrap();
    let s = store(&dir);
    let p = s.default_file("t_empty");
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(&p, "  \n").unwrap();
    assert_eq!(s.load("t_empty").unwrap(), None);
}

#[test]
fn env_takes_precedence_over_file() {
    let _l = lock();
    let dir = tempfile::tempdir().unwrap();
    let s = store(&dir);
    s.save("t_prec", "from-file", &SaveTarget::File(None))
        .unwrap();
    let _e = EnvGuard::set(&[("ADV_T_PREC_SESSION", " session=from-env \n")]);
    let c = s.load("t_prec").unwrap().unwrap();
    assert_eq!(c.token, "from-env");
    assert_eq!(c.source, CredentialSource::Env("ADV_T_PREC_SESSION".into()));
}

#[test]
fn empty_env_falls_through_to_file() {
    let _l = lock();
    let dir = tempfile::tempdir().unwrap();
    let s = store(&dir);
    s.save("t_emptyenv", "from-file", &SaveTarget::File(None))
        .unwrap();
    let _e = EnvGuard::set(&[("ADV_T_EMPTYENV_SESSION", "  ")]);
    assert_eq!(s.load("t_emptyenv").unwrap().unwrap().token, "from-file");
}

#[test]
fn file_env_var_overrides_default_path() {
    let _l = lock();
    let dir = tempfile::tempdir().unwrap();
    let s = store(&dir);
    // a token at the default path that must be ignored
    s.save("t_fenv", "default-path", &SaveTarget::File(None))
        .unwrap();
    let custom = dir.path().join("custom").join("tok.txt");
    let _e = EnvGuard::set(&[("ADV_T_FENV_SESSION_FILE", custom.to_str().unwrap())]);
    assert_eq!(s.token_file("t_fenv"), custom);

    // missing override file → not found (does not fall back to the default path)
    assert_eq!(s.load("t_fenv").unwrap(), None);

    // save(File(None)) honours the override
    let src = s
        .save("t_fenv", "custom-path", &SaveTarget::File(None))
        .unwrap();
    assert_eq!(src, CredentialSource::File(custom.clone()));
    let c = s.load("t_fenv").unwrap().unwrap();
    assert_eq!(c.token, "custom-path");
    assert_eq!(c.source, CredentialSource::File(custom.clone()));

    // clear removes both the override file and the default file
    s.clear("t_fenv").unwrap();
    assert!(!custom.exists());
    assert!(!s.default_file("t_fenv").exists());
}

#[test]
fn keyring_disabled_save_errors_and_load_skips() {
    let _l = lock();
    let dir = tempfile::tempdir().unwrap();
    let s = store(&dir);
    assert!(matches!(
        s.save("t_kr", TOKEN, &SaveTarget::Keyring),
        Err(AuthError::Keyring(_))
    ));
    assert_eq!(s.load("t_kr").unwrap(), None);
    s.clear("t_kr").unwrap();
}

#[test]
fn save_rejects_empty_token() {
    let _l = lock();
    let dir = tempfile::tempdir().unwrap();
    assert!(matches!(
        store(&dir).save("t_e", " session= ", &SaveTarget::File(None)),
        Err(AuthError::Validation(_))
    ));
}

// ---------- login ----------

struct MockValidator {
    /// `Some(user)` → accepted; `None` → rejected.
    accept: Option<Option<String>>,
    seen: Mutex<Vec<String>>,
}
impl MockValidator {
    fn ok(user: Option<&str>) -> Self {
        Self {
            accept: Some(user.map(String::from)),
            seen: Mutex::new(vec![]),
        }
    }
    fn reject() -> Self {
        Self {
            accept: None,
            seen: Mutex::new(vec![]),
        }
    }
}
#[async_trait::async_trait]
impl TokenValidator for MockValidator {
    async fn validate(&self, token: &str) -> Result<Option<String>, AuthError> {
        self.seen.lock().unwrap().push(token.to_owned());
        self.accept.clone().ok_or(AuthError::Invalid)
    }
}

struct FailingValidator;
#[async_trait::async_trait]
impl TokenValidator for FailingValidator {
    async fn validate(&self, _: &str) -> Result<Option<String>, AuthError> {
        Err(AuthError::Validation("network down".into()))
    }
}

#[tokio::test]
async fn login_with_token_valid_saves() {
    let _l = alock().await;
    let dir = tempfile::tempdir().unwrap();
    let s = store(&dir);
    let v = MockValidator::ok(Some("alice"));
    let user = login_with_token(
        &s,
        &v,
        "t_lv",
        &format!(" session={TOKEN} "),
        &SaveTarget::File(None),
    )
    .await
    .unwrap();
    assert_eq!(user.as_deref(), Some("alice"));
    assert_eq!(v.seen.lock().unwrap().as_slice(), [TOKEN.to_string()]);
    assert_eq!(s.load("t_lv").unwrap().unwrap().token, TOKEN);
}

#[tokio::test]
async fn login_with_token_invalid_does_not_save() {
    let _l = alock().await;
    let dir = tempfile::tempdir().unwrap();
    let s = store(&dir);
    let err = login_with_token(
        &s,
        &MockValidator::reject(),
        "t_li",
        TOKEN,
        &SaveTarget::File(None),
    )
    .await
    .unwrap_err();
    assert!(matches!(err, AuthError::Invalid));
    assert_eq!(s.load("t_li").unwrap(), None);

    let err = login_with_token(
        &s,
        &FailingValidator,
        "t_li",
        TOKEN,
        &SaveTarget::File(None),
    )
    .await
    .unwrap_err();
    assert!(matches!(err, AuthError::Validation(_)));
    assert_eq!(s.load("t_li").unwrap(), None);
}

#[tokio::test]
async fn login_with_token_empty() {
    let _l = alock().await;
    let dir = tempfile::tempdir().unwrap();
    let v = MockValidator::ok(None);
    let err = login_with_token(&store(&dir), &v, "t_le", "  ", &SaveTarget::File(None))
        .await
        .unwrap_err();
    assert!(matches!(err, AuthError::Validation(_)));
    assert!(v.seen.lock().unwrap().is_empty());
}

#[derive(Default)]
struct FakeIo {
    input: Option<std::io::Result<String>>,
    opened: Vec<String>,
    messages: Vec<String>,
    prompts: Vec<String>,
    fail_open: bool,
}
#[async_trait::async_trait]
impl PromptIo for FakeIo {
    fn message(&mut self, text: &str) -> std::io::Result<()> {
        self.messages.push(text.to_owned());
        Ok(())
    }
    fn open_url(&mut self, url: &str) -> std::io::Result<()> {
        self.opened.push(url.to_owned());
        if self.fail_open {
            Err(std::io::Error::other("no browser"))
        } else {
            Ok(())
        }
    }
    async fn read_secret(&mut self, prompt: &str) -> std::io::Result<String> {
        self.prompts.push(prompt.to_owned());
        self.input.take().expect("read_secret called twice")
    }
}

fn opts(open_browser: bool) -> LoginOptions<'static> {
    LoginOptions {
        service: "t_paste",
        login_url: "https://adventofcode.com/auth/login",
        open_browser,
        target: SaveTarget::File(None),
    }
}

#[tokio::test]
async fn paste_flow_happy_path() {
    let _l = alock().await;
    let dir = tempfile::tempdir().unwrap();
    let s = store(&dir);
    let mut io = FakeIo {
        input: Some(Ok(format!("session={TOKEN}\r\n"))),
        ..Default::default()
    };
    let user = login_paste_with(&mut io, &s, &MockValidator::ok(Some("bob")), opts(true))
        .await
        .unwrap();
    assert_eq!(user.as_deref(), Some("bob"));
    assert_eq!(io.opened, ["https://adventofcode.com/auth/login"]);
    assert_eq!(io.prompts.len(), 1);
    assert!(io.messages.iter().any(|m| m.contains("F12")));
    assert!(io.messages.iter().all(|m| !m.contains(TOKEN)));
    assert_eq!(s.load("t_paste").unwrap().unwrap().token, TOKEN);
}

#[tokio::test]
async fn paste_flow_no_browser_and_open_failure() {
    let _l = alock().await;
    let dir = tempfile::tempdir().unwrap();
    let s = store(&dir);
    let mut io = FakeIo {
        input: Some(Ok(TOKEN.into())),
        ..Default::default()
    };
    login_paste_with(&mut io, &s, &MockValidator::ok(None), opts(false))
        .await
        .unwrap();
    assert!(io.opened.is_empty());

    let mut io = FakeIo {
        input: Some(Ok(TOKEN.into())),
        fail_open: true,
        ..Default::default()
    };
    login_paste_with(&mut io, &s, &MockValidator::ok(None), opts(true))
        .await
        .unwrap();
    assert!(io.messages.iter().any(|m| m.contains("manually")));
}

#[tokio::test]
async fn paste_flow_empty_input_cancels() {
    let _l = alock().await;
    let dir = tempfile::tempdir().unwrap();
    let s = store(&dir);
    let v = MockValidator::ok(None);
    let mut io = FakeIo {
        input: Some(Ok("  \n".into())),
        ..Default::default()
    };
    let err = login_paste_with(&mut io, &s, &v, opts(false))
        .await
        .unwrap_err();
    assert!(matches!(err, AuthError::Cancelled));
    assert!(v.seen.lock().unwrap().is_empty());

    let mut io = FakeIo {
        input: Some(Err(std::io::Error::from(std::io::ErrorKind::UnexpectedEof))),
        ..Default::default()
    };
    let err = login_paste_with(&mut io, &s, &v, opts(false))
        .await
        .unwrap_err();
    assert!(matches!(err, AuthError::Cancelled));
    assert_eq!(s.load("t_paste").unwrap(), None);
}

#[tokio::test]
async fn paste_flow_invalid_token() {
    let _l = alock().await;
    let dir = tempfile::tempdir().unwrap();
    let s = store(&dir);
    let mut io = FakeIo {
        input: Some(Ok(TOKEN.into())),
        ..Default::default()
    };
    let err = login_paste_with(&mut io, &s, &MockValidator::reject(), opts(false))
        .await
        .unwrap_err();
    assert!(matches!(err, AuthError::Invalid));
    assert_eq!(s.load("t_paste").unwrap(), None);
}

#[tokio::test]
async fn status_reports_source_and_validation() {
    let _l = alock().await;
    let dir = tempfile::tempdir().unwrap();
    let s = store(&dir);
    let st = auth_status(&s, None, "t_st").await.unwrap();
    assert_eq!(
        st,
        AuthStatus {
            source: None,
            validated: None
        }
    );

    s.save("t_st", TOKEN, &SaveTarget::File(None)).unwrap();
    let st = auth_status(&s, Some(&MockValidator::ok(Some("carol"))), "t_st")
        .await
        .unwrap();
    assert!(matches!(st.source, Some(CredentialSource::File(_))));
    assert_eq!(st.validated, Some(Ok(Some("carol".into()))));

    let st = auth_status(&s, Some(&MockValidator::reject()), "t_st")
        .await
        .unwrap();
    assert!(matches!(st.validated, Some(Err(_))));
}
