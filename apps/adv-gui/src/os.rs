//! Desktop integration: open a file with its default app or an "open with" chooser, show it in
//! the file manager, open a terminal in a folder.
//!
//! Each action is a list of candidate commands ([`Launch`]), built by a pure function so it can
//! be tested without starting anything; [`run_first`] starts the first one that works. Nothing
//! here blocks the UI for long: programs are started detached (only a `dbus-send` probe on
//! Linux is waited for, briefly).

use std::path::{Path, PathBuf};

/// One way to perform an action.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Launch {
    pub program: String,
    pub args: Vec<String>,
    pub cwd: Option<PathBuf>,
    /// Windows: pass `args` verbatim (no quoting), for programs that parse their command line
    /// themselves (`explorer /select,"…"`, `rundll32`).
    pub raw: bool,
    /// Windows: start in a new console window (shells).
    pub new_console: bool,
    /// Wait for it and count a non-zero exit as failure (fast probes like `dbus-send`).
    pub wait: bool,
}

impl Launch {
    fn new(program: &str, args: &[&str]) -> Self {
        Self {
            program: program.into(),
            args: args.iter().map(|a| a.to_string()).collect(),
            cwd: None,
            raw: false,
            new_console: false,
            wait: false,
        }
    }
    fn in_dir(mut self, dir: &Path) -> Self {
        self.cwd = Some(dir.to_path_buf());
        self
    }
}

/// Target platform for the builders (a parameter, so every platform's commands are testable).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    Windows,
    MacOs,
    /// Linux and other freedesktop systems.
    Unix,
}

impl Platform {
    pub fn current() -> Self {
        if cfg!(windows) {
            Platform::Windows
        } else if cfg!(target_os = "macos") {
            Platform::MacOs
        } else {
            Platform::Unix
        }
    }
}

fn s(p: &Path) -> String {
    p.display().to_string()
}

/// The label of the "open with" action on this platform, or `None` when there is no such
/// action (Linux has no portable chooser).
pub fn open_with_label(platform: Platform) -> Option<&'static str> {
    match platform {
        Platform::Windows => Some("Open with…"),
        Platform::MacOs => Some("Open in text editor"),
        Platform::Unix => None,
    }
}

/// Windows: the system "Open with" dialog. macOS: the default text editor (macOS has no chooser
/// dialog to call).
pub fn open_with_commands(platform: Platform, file: &Path) -> Vec<Launch> {
    match platform {
        Platform::Windows => {
            // OpenAs_RunDLL takes the rest of the command line as the path, unquoted.
            let mut l = Launch::new("rundll32.exe", &["shell32.dll,OpenAs_RunDLL", &s(file)]);
            l.raw = true;
            vec![l]
        }
        Platform::MacOs => vec![Launch::new("open", &["-t", &s(file)])],
        Platform::Unix => Vec::new(),
    }
}

/// Show `path` selected in the file manager (a folder is opened).
pub fn reveal_commands(platform: Platform, path: &Path) -> Vec<Launch> {
    let parent = path.parent().map(Path::to_path_buf).unwrap_or_else(|| path.to_path_buf());
    match platform {
        Platform::Windows => {
            let mut select = Launch::new("explorer.exe", &[&format!("/select,\"{}\"", s(path))]);
            select.raw = true;
            if path.is_dir() { vec![Launch::new("explorer.exe", &[&s(path)])] } else { vec![select] }
        }
        Platform::MacOs => {
            if path.is_dir() {
                vec![Launch::new("open", &[&s(path)])]
            } else {
                vec![Launch::new("open", &["-R", &s(path)])]
            }
        }
        Platform::Unix => {
            if path.is_dir() {
                return vec![Launch::new("xdg-open", &[&s(path)])];
            }
            let mut show = Launch::new(
                "dbus-send",
                &[
                    "--session",
                    "--print-reply",
                    "--dest=org.freedesktop.FileManager1",
                    "--type=method_call",
                    "/org/freedesktop/FileManager1",
                    "org.freedesktop.FileManager1.ShowItems",
                    &format!("array:string:{}", file_uri(path)),
                    "string:",
                ],
            );
            show.wait = true;
            vec![show, Launch::new("xdg-open", &[&s(&parent)])]
        }
    }
}

/// A terminal whose working directory is `dir`. `$TERMINAL` (Unix) is tried first when set.
pub fn terminal_commands(platform: Platform, dir: &Path, env_terminal: Option<&str>) -> Vec<Launch> {
    match platform {
        Platform::Windows => {
            let mut ps = Launch::new("powershell.exe", &["-NoExit"]).in_dir(dir);
            ps.new_console = true;
            let mut cmd = Launch::new("cmd.exe", &[]).in_dir(dir);
            cmd.new_console = true;
            vec![Launch::new("wt.exe", &["-d", &s(dir)]), ps, cmd]
        }
        Platform::MacOs => vec![Launch::new("open", &["-a", "Terminal", &s(dir)])],
        Platform::Unix => {
            let mut out: Vec<Launch> = Vec::new();
            if let Some(t) = env_terminal.map(str::trim).filter(|t| !t.is_empty()) {
                out.push(Launch::new(t, &[]).in_dir(dir));
            }
            for t in [
                "x-terminal-emulator",
                "gnome-terminal",
                "konsole",
                "xfce4-terminal",
                "kitty",
                "alacritty",
                "wezterm",
                "foot",
                "xterm",
            ] {
                out.push(Launch::new(t, &[]).in_dir(dir));
            }
            out
        }
    }
}

/// `file:///a/b%20c` (percent-encoding everything but unreserved characters and `/`).
fn file_uri(path: &Path) -> String {
    let mut out = String::from("file://");
    for b in path.to_string_lossy().bytes() {
        if b.is_ascii_alphanumeric() || b"-._~/".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Start the first candidate that starts (and, for `wait` ones, succeeds).
pub fn run_first(candidates: &[Launch]) -> Result<(), String> {
    let mut last = String::from("not supported on this platform");
    for l in candidates {
        match spawn(l) {
            Ok(()) => return Ok(()),
            Err(e) => last = format!("{}: {e}", l.program),
        }
    }
    Err(last)
}

fn spawn(l: &Launch) -> Result<(), String> {
    let mut cmd = std::process::Command::new(&l.program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        if l.raw {
            for a in &l.args {
                cmd.raw_arg(a);
            }
        } else {
            cmd.args(&l.args);
        }
        const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;
        if l.new_console {
            cmd.creation_flags(CREATE_NEW_CONSOLE);
        }
    }
    #[cfg(not(windows))]
    cmd.args(&l.args);
    if let Some(d) = &l.cwd {
        cmd.current_dir(d);
    }
    cmd.stdin(std::process::Stdio::null());
    if l.wait {
        cmd.stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
        let status = cmd.status().map_err(|e| e.to_string())?;
        return if status.success() { Ok(()) } else { Err(format!("exited with {status}")) };
    }
    let mut child = cmd.spawn().map_err(|e| e.to_string())?;
    // Reap it in the background (no zombie on Unix); the UI never waits.
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

/// Open `path` with the OS default app.
pub fn open_default(path: &Path) -> Result<(), String> {
    open::that_detached(path).map_err(|e| e.to_string())
}

pub fn open_with(path: &Path) -> Result<(), String> {
    run_first(&open_with_commands(Platform::current(), path))
}

pub fn reveal(path: &Path) -> Result<(), String> {
    run_first(&reveal_commands(Platform::current(), path))
}

pub fn open_terminal(dir: &Path) -> Result<(), String> {
    let term = std::env::var("TERMINAL").ok();
    run_first(&terminal_commands(Platform::current(), dir, term.as_deref()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_commands() {
        let f = Path::new(r"C:\Users\me\My Config\config.toml");
        let w = open_with_commands(Platform::Windows, f);
        assert_eq!(w[0].program, "rundll32.exe");
        assert_eq!(w[0].args, ["shell32.dll,OpenAs_RunDLL", r"C:\Users\me\My Config\config.toml"]);
        assert!(w[0].raw);
        let r = reveal_commands(Platform::Windows, f);
        assert_eq!(r[0].args, [r#"/select,"C:\Users\me\My Config\config.toml""#]);
        let t = terminal_commands(Platform::Windows, Path::new(r"C:\x"), Some("ignored"));
        assert_eq!(t.iter().map(|l| l.program.as_str()).collect::<Vec<_>>(), ["wt.exe", "powershell.exe", "cmd.exe"]);
        assert_eq!(t[0].args, ["-d", r"C:\x"]);
        assert!(t[1].new_console && t[1].cwd.as_deref() == Some(Path::new(r"C:\x")));
        assert_eq!(open_with_label(Platform::Windows), Some("Open with…"));
    }

    #[test]
    fn mac_and_unix_commands() {
        let f = Path::new("/home/me/my cfg/config.toml");
        assert_eq!(open_with_commands(Platform::MacOs, f)[0].args, ["-t", "/home/me/my cfg/config.toml"]);
        assert_eq!(reveal_commands(Platform::MacOs, f)[0].args, ["-R", "/home/me/my cfg/config.toml"]);
        assert_eq!(terminal_commands(Platform::MacOs, Path::new("/d"), None)[0].args, ["-a", "Terminal", "/d"]);
        assert!(open_with_commands(Platform::Unix, f).is_empty());
        assert_eq!(open_with_label(Platform::Unix), None);
        let r = reveal_commands(Platform::Unix, f);
        assert_eq!(r[0].program, "dbus-send");
        assert!(r[0].wait);
        assert!(r[0].args.contains(&"array:string:file:///home/me/my%20cfg/config.toml".to_string()), "{r:?}");
        assert_eq!(r[1].args, ["/home/me/my cfg"]);
        let t = terminal_commands(Platform::Unix, Path::new("/d"), Some("foot"));
        assert_eq!(t[0].program, "foot");
        assert!(t.iter().all(|l| l.cwd.as_deref() == Some(Path::new("/d"))));
        assert_eq!(terminal_commands(Platform::Unix, Path::new("/d"), Some(" "))[0].program, "x-terminal-emulator");
    }

    #[test]
    fn nothing_to_run_is_an_error() {
        assert!(run_first(&[]).is_err());
        assert!(run_first(&[Launch::new("definitely-not-a-program-adv", &[])]).is_err());
    }
}
