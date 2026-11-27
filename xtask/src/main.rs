//! `cargo xtask <task>`
//!
//! * `sdk-test` — run every SDK's kit conformance runner against `sdk/spec/kit/*.json`.
//!   SDKs whose runner is not present yet are reported as skipped.

use std::path::{Path, PathBuf};
use std::process::Command;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_path_buf()
}

struct Sdk {
    name: &'static str,
    /// File whose existence means the runner is implemented.
    marker: &'static str,
    cwd: &'static str,
    cmd: &'static [&'static str],
}

const SDKS: &[Sdk] = &[
    Sdk {
        name: "rust",
        marker: "crates/adv-sdk/tests/conformance.rs",
        cwd: ".",
        cmd: &["cargo", "test", "-q", "-p", "adv-sdk", "--test", "conformance"],
    },
    Sdk { name: "go", marker: "sdk/go/kit/conformance_test.go", cwd: "sdk/go", cmd: &["go", "test", "./..."] },
    Sdk {
        name: "python",
        marker: "sdk/python/conformance.py",
        cwd: ".",
        cmd: &["python", "-I", "sdk/python/conformance.py"],
    },
    Sdk {
        name: "typescript",
        marker: "sdk/typescript/conformance.ts",
        cwd: ".",
        cmd: &["node", "sdk/typescript/conformance.ts"],
    },
];

fn sdk_test(only: Option<&str>) -> anyhow::Result<()> {
    let root = root();
    let mut failed = vec![];
    for sdk in SDKS.iter().filter(|s| only.is_none_or(|o| o == s.name)) {
        if !root.join(sdk.marker).exists() {
            println!("[skip] {:<10} (no runner at {})", sdk.name, sdk.marker);
            continue;
        }
        println!("[run ] {:<10} {}", sdk.name, sdk.cmd.join(" "));
        let status = Command::new(sdk.cmd[0])
            .args(&sdk.cmd[1..])
            .current_dir(root.join(sdk.cwd))
            .env("ADV_SPEC_DIR", root.join("sdk/spec/kit"))
            .status();
        match status {
            Ok(s) if s.success() => println!("[ ok ] {}", sdk.name),
            Ok(s) => {
                println!("[FAIL] {} ({s})", sdk.name);
                failed.push(sdk.name);
            }
            Err(e) => {
                println!("[FAIL] {} (could not start: {e})", sdk.name);
                failed.push(sdk.name);
            }
        }
    }
    if failed.is_empty() { Ok(()) } else { anyhow::bail!("conformance failed: {}", failed.join(", ")) }
}

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(|s| s.as_str()) {
        Some("sdk-test") => sdk_test(args.get(1).map(|s| s.as_str())),
        _ => {
            eprintln!("usage: cargo xtask sdk-test [rust|go|python|typescript]");
            std::process::exit(2)
        }
    }
}
