//! Test helper solution for `tests/core.rs` (adv-tui). Not part of the public API.
//!
//! `adv-app-fake-solution [key=value...] [protocol flags appended by the runner...]`
//!
//! Reads integers from stdin. Part 1 answers their sum, part 2 their maximum. At verbosity >= 1
//! it logs a line; at >= 2 it declares a `text` view and emits one snapshot + frame per number
//! (so the timeline has one frame per input number). It also prints one stderr line.
//!
//! | option        | effect                                     |
//! |---------------|--------------------------------------------|
//! | `sleep=MS`    | sleep before answering                     |
//! | `answer=V`    | answer `V` instead of computing            |
//! | `exit=N`      | exit with code `N` after answering         |

use std::io::Read;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let flag = |name: &str| args.windows(2).find(|w| w[0] == name).map(|w| w[1].clone());
    let opt = |key: &str| args.iter().find_map(|a| a.strip_prefix(&format!("{key}=")).map(str::to_string));
    let part: u8 = flag("--part").and_then(|v| v.parse().ok()).unwrap_or(1);
    let verbosity: u8 = flag("--verbosity").and_then(|v| v.parse().ok()).unwrap_or(0);

    let mut input = String::new();
    let _ = std::io::stdin().read_to_string(&mut input);
    let nums: Vec<i64> = input.split_whitespace().filter_map(|t| t.parse().ok()).collect();

    if verbosity >= 1 {
        println!(r#"{{"$adv":"log","level":"info","msg":"fake part {part}: {} numbers"}}"#, nums.len());
    }
    if verbosity >= 2 {
        println!(r#"{{"$adv":"view","id":"acc","kind":"text","title":"Accumulator"}}"#);
        let mut acc = 0i64;
        for (i, n) in nums.iter().enumerate() {
            acc = if part == 1 { acc + n } else { acc.max(*n) };
            println!(r#"{{"$adv":"snapshot","id":"acc","data":{{"text":"{acc}"}}}}"#);
            println!(r#"{{"$adv":"frame","label":"step {i}"}}"#);
        }
    }
    println!("plain output line");
    eprintln!("fake stderr line");

    if let Some(ms) = opt("sleep").and_then(|v| v.parse::<u64>().ok()) {
        std::thread::sleep(std::time::Duration::from_millis(ms));
    }
    let answer = opt("answer").unwrap_or_else(|| {
        let v = if part == 1 { nums.iter().sum::<i64>() } else { nums.iter().copied().max().unwrap_or(0) };
        v.to_string()
    });
    println!(r#"{{"$adv":"answer","value":"{answer}"}}"#);
    if let Some(code) = opt("exit").and_then(|v| v.parse::<i32>().ok()) {
        std::process::exit(code);
    }
}
