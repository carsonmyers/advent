//! `adv-e2e-echo`: a zero-SDK "solution" for the e2e tests. No dependencies, no protocol library.
//!
//! - Part 1: the sum of every integer in stdin. Part 2: the number of non-empty lines.
//! - `--verbosity >= 1` also prints a hand-written `log` message (plus a plain text line).
//! - `--verbosity >= 2` declares a `grid` view with the input lines and ends one frame.
//! - Env `ECHO_STDERR` set: writes it to stderr first.

use std::io::Read;

fn arg(args: &[String], name: &str) -> Option<String> {
    let flag = format!("--{name}");
    let mut found = None;
    for (i, a) in args.iter().enumerate() {
        if *a == flag {
            found = args.get(i + 1).cloned();
        } else if let Some(v) = a.strip_prefix(&format!("{flag}=")) {
            found = Some(v.to_string());
        }
    }
    found
}

fn json_str(s: &str) -> String {
    let mut o = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let part: u8 = arg(&args, "part").and_then(|p| p.parse().ok()).unwrap_or(1);
    let verbosity: u8 = arg(&args, "verbosity").and_then(|p| p.parse().ok()).unwrap_or(0);
    let mut input = String::new();
    std::io::stdin().read_to_string(&mut input).expect("stdin");
    if let Ok(msg) = std::env::var("ECHO_STDERR") {
        eprintln!("{msg}");
    }
    let lines: Vec<&str> = input.lines().filter(|l| !l.trim().is_empty()).collect();
    if verbosity >= 1 {
        println!("{{\"$adv\":\"log\",\"msg\":{}}}", json_str(&format!("echo got {} line(s)", lines.len())));
        println!("plain text line");
    }
    if verbosity >= 2 {
        let rows: Vec<String> = lines.iter().map(|l| json_str(l)).collect();
        println!("{{\"$adv\":\"view\",\"id\":\"in\",\"kind\":\"grid\",\"title\":\"Echo\"}}");
        println!("{{\"$adv\":\"snapshot\",\"id\":\"in\",\"data\":{{\"rows\":[{}]}}}}", rows.join(","));
        println!("{{\"$adv\":\"frame\",\"label\":\"done\"}}");
    }
    let answer: i64 = if part == 1 {
        let mut sum = 0i64;
        let mut cur = String::new();
        for c in input.chars().chain(std::iter::once(' ')) {
            if c.is_ascii_digit() || (c == '-' && cur.is_empty()) {
                cur.push(c);
            } else {
                if let Ok(n) = cur.parse::<i64>() {
                    sum += n;
                }
                cur.clear();
            }
        }
        sum
    } else {
        lines.len() as i64
    };
    println!("{answer}");
}
