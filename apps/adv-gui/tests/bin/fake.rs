//! Helper solution for the headless smoke test (`tests/smoke.rs`). Not part of the app.
//!
//! Reads integers from stdin; part 1 answers their sum, part 2 their maximum. It always logs one
//! protocol line; at verbosity >= 2 it declares a `text` view and emits one snapshot + frame per
//! number. It also writes a plain stdout line and a stderr line.

use std::io::Read;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let flag = |name: &str| args.windows(2).find(|w| w[0] == name).map(|w| w[1].clone());
    let part: u8 = flag("--part").and_then(|v| v.parse().ok()).unwrap_or(1);
    let verbosity: u8 = flag("--verbosity").and_then(|v| v.parse().ok()).unwrap_or(0);

    let mut input = String::new();
    let _ = std::io::stdin().read_to_string(&mut input);
    let nums: Vec<i64> = input.split_whitespace().filter_map(|t| t.parse().ok()).collect();

    println!(r#"{{"$adv":"log","level":"info","msg":"gui fake part {part}: {} numbers"}}"#, nums.len());
    if verbosity >= 2 {
        println!(r#"{{"$adv":"view","id":"acc","kind":"text","title":"Accumulator"}}"#);
        let mut acc = 0i64;
        for (i, n) in nums.iter().enumerate() {
            acc = if part == 1 { acc + n } else { acc.max(*n) };
            println!(r#"{{"$adv":"snapshot","id":"acc","data":{{"text":"acc={acc}"}}}}"#);
            println!(r#"{{"$adv":"frame","label":"step {i}"}}"#);
        }
    }
    println!("plain output line");
    eprintln!("fake stderr line");
    let v = if part == 1 { nums.iter().sum::<i64>() } else { nums.iter().copied().max().unwrap_or(0) };
    println!(r#"{{"$adv":"answer","value":"{v}"}}"#);
}
