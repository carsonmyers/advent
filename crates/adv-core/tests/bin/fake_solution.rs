//! Test helper for the runner integration tests (`tests/runner.rs`). Not part of the public API.
//!
//! `fake_solution <mode> [mode args...] [protocol args appended by the runner...]`
//!
//! | mode               | behaviour                                                              |
//! |--------------------|------------------------------------------------------------------------|
//! | `answer V`         | hello + log + `answer` message with V, then a plain trailing line      |
//! | `sum`              | sums the integers on stdin and prints the sum as plain text           |
//! | `args`             | prints `arg:<a>` per argument, `env:K=V` for ADV_* / FAKE_*, `cwd:<dir>` |
//! | `sleep`            | sleeps forever                                                         |
//! | `tree FILE`        | spawns `heartbeat FILE` as a child, prints `spawned`, sleeps forever   |
//! | `orphan FILE`      | spawns `heartbeat FILE` as a child, prints `spawned`, exits 0          |
//! | `heartbeat FILE`   | writes an increasing counter to FILE every 20 ms, forever              |
//! | `exit N`           | prints `partial`, exits with code N                                    |
//! | `flood N`          | prints N plain lines, then an `answer` message `done`                  |
//! | `longline N`       | prints one line of N `x`s, then `after`                                |
//! | `build-ok`         | prints `compiling` (stdout) and `warning: fake` (stderr), exits 0      |

use std::io::{Read, Write};
use std::time::Duration;

#[allow(clippy::zombie_processes)] // `tree`/`orphan` deliberately leave their child running
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let arg = |i: usize| args.get(i).cloned().unwrap_or_default();
    match arg(0).as_str() {
        "answer" => {
            let _ = read_stdin();
            println!(r#"{{"$adv":"hello","protocol":1,"sdk":"fake/0"}}"#);
            println!(r#"{{"$adv":"log","msg":"working"}}"#);
            println!(r#"{{"$adv":"answer","value":"{}"}}"#, arg(1));
            println!("trailing text");
        }
        "sum" => {
            let input = read_stdin();
            let sum: i64 = input.split_whitespace().filter_map(|t| t.parse::<i64>().ok()).sum();
            eprintln!("summing");
            println!("debug");
            println!("{sum}");
        }
        "args" => {
            for a in &args[1..] {
                println!("arg:{a}");
            }
            let mut vars: Vec<(String, String)> =
                std::env::vars().filter(|(k, _)| k.starts_with("ADV_") || k.starts_with("FAKE_")).collect();
            vars.sort();
            for (k, v) in vars {
                println!("env:{k}={v}");
            }
            println!("cwd:{}", std::env::current_dir().unwrap().display());
            eprintln!("to stderr");
        }
        "sleep" => sleep_forever(),
        "tree" | "orphan" => {
            let me = std::env::current_exe().unwrap();
            let child = std::process::Command::new(me)
                .args(["heartbeat", &arg(1)])
                .stdin(std::process::Stdio::null())
                .spawn()
                .unwrap();
            println!("spawned {}", child.id());
            std::io::stdout().flush().unwrap();
            if arg(0) == "tree" {
                sleep_forever();
            }
        }
        "heartbeat" => {
            let path = arg(1);
            let mut n: u64 = 0;
            loop {
                n += 1;
                let _ = std::fs::write(&path, n.to_string());
                std::thread::sleep(Duration::from_millis(20));
            }
        }
        "exit" => {
            println!("partial");
            std::process::exit(arg(1).parse().unwrap_or(1));
        }
        "flood" => {
            let n: usize = arg(1).parse().unwrap();
            let out = std::io::stdout();
            let mut out = out.lock();
            for i in 0..n {
                writeln!(out, "line {i}").unwrap();
            }
            writeln!(out, r#"{{"$adv":"answer","value":"done"}}"#).unwrap();
        }
        "longline" => {
            let n: usize = arg(1).parse().unwrap();
            println!("{}", "x".repeat(n));
            println!("after");
        }
        "build-ok" => {
            println!("compiling");
            eprintln!("warning: fake");
        }
        other => {
            eprintln!("fake_solution: unknown mode {other:?}");
            std::process::exit(2);
        }
    }
}

fn read_stdin() -> String {
    let mut s = String::new();
    std::io::stdin().read_to_string(&mut s).unwrap();
    s
}

fn sleep_forever() -> ! {
    loop {
        std::thread::sleep(Duration::from_secs(60));
    }
}
