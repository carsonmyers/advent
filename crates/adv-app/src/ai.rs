//! "Find samples": ask an LLM to read the puzzle text and pick out the examples.
//!
//! The command comes from `ai.command` (default: the Claude Code CLI, so it runs on the account
//! `claude` is signed in to; adv holds no keys). Only the puzzle *description* is sent, never
//! the puzzle input.
//!
//! The model returns at least one test case: answers the text states, or, when it states none
//! for an example, answers worked out from the rules (marked `derived`). The reply is checked
//! against the page: every line of an input must occur in the description (so examples can be
//! reformatted, `+1, -2` → one per line, or combined, but not invented), and an answer that is
//! not on the page counts as worked out. Samples with a worked-out answer get the
//! [`SampleSource::AiDerived`] source so the UIs can flag them.

use adv_core::doc::{Block, Doc, Inline};
use adv_core::provider::PuzzleDescription;
use adv_core::samples::{Sample, SampleSource};
use serde::Deserialize;
use std::process::Stdio;
use std::time::Duration;
use tokio::io::AsyncWriteExt;

/// JSON schema of the answer (substituted for `{schema}` in `ai.command`).
pub const SCHEMA: &str = r#"{"type":"object","properties":{"samples":{"type":"array","items":{"type":"object","properties":{"input":{"type":"string"},"answers":{"type":"array","items":{"type":"object","properties":{"part":{"type":"integer"},"answer":{"type":"string"},"derived":{"type":"boolean"}},"required":["part","answer","derived"]}}},"required":["input","answers"]}}},"required":["samples"]}"#;

/// How long the command may take.
const TIMEOUT: Duration = Duration::from_secs(180);

const INSTRUCTIONS: &str = "\
You read a programming puzzle and turn its examples into test cases: an input file and the answer a correct \
solution prints for it. Always return at least one test case for every part shown.

- `input`: the example input exactly as a puzzle input file would contain it. Multi-line inputs keep their lines. \
If the text gives a list inline (for example `+1, -2, +3`) but the real input has one item per line, put one item per \
line. Only use example inputs from the text; you may combine example lines into one input when the real input is a \
list of such lines (in the order the text gives them).
- `answers`: one entry per part: the part number, the answer to that part's question for this input, and `derived`.
  - When the text states the answer for this exact input, copy it as written: `derived: false`.
  - When it does not (it only describes what each example does, or gives intermediate states), work the answer out \
by applying the puzzle's rules exactly, from the stated starting state, and give `derived: true`. Do the arithmetic \
carefully and give a plain value (digits, no separators or units).

Prefer examples with stated answers; add worked-out ones only for parts that have no stated answer. Skip examples \
that only work with different settings than the real puzzle (fewer steps, a smaller grid, another target value) \
unless nothing else exists. If part 2 reuses an earlier example with a new answer, give that input once with both answers.
Reply with JSON only, in this shape: \
{\"samples\": [{\"input\": \"...\", \"answers\": [{\"part\": 1, \"answer\": \"...\", \"derived\": false}]}]}
";

/// The full prompt (written to the command's stdin).
pub fn prompt(desc: &PuzzleDescription) -> String {
    let mut out = format!("{INSTRUCTIONS}\n# {}\n", desc.title);
    for p in &desc.parts {
        out.push_str(&format!("\n## Part {}\n\n", p.part));
        out.push_str(&markdown(&p.doc));
        out.push('\n');
    }
    out
}

/// Markdown-ish rendering that keeps what matters to the model: code spans, code blocks and
/// emphasis (AoC marks answers with emphasised code).
fn markdown(doc: &Doc) -> String {
    fn inl(v: &[Inline], out: &mut String) {
        for i in v {
            match i {
                Inline::Text { text } | Inline::Link { text, .. } => out.push_str(text),
                Inline::Em { text } => out.push_str(&format!("*{text}*")),
                Inline::Code { text } => out.push_str(&format!("`{text}`")),
                Inline::CodeEm { text } => out.push_str(&format!("**`{text}`**")),
            }
        }
    }
    let mut out = String::new();
    for b in &doc.blocks {
        match b {
            Block::Heading { inlines, .. } | Block::Para { inlines } => inl(inlines, &mut out),
            Block::Code { text } => {
                out.push_str("```\n");
                out.push_str(text.trim_end_matches('\n'));
                out.push_str("\n```");
            }
            Block::List { items, .. } => {
                for (n, it) in items.iter().enumerate() {
                    if n > 0 {
                        out.push('\n');
                    }
                    out.push_str("- ");
                    inl(it, &mut out);
                }
            }
            Block::Rule => out.push_str("---"),
        }
        out.push_str("\n\n");
    }
    out
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Found {
    pub input: String,
    #[serde(default)]
    pub answers: Vec<FoundAnswer>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct FoundAnswer {
    pub part: u8,
    #[serde(deserialize_with = "string_or_number")]
    pub answer: String,
    /// Worked out from the rules rather than stated in the text.
    #[serde(default)]
    pub derived: bool,
}

fn string_or_number<'de, D: serde::Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    match serde_json::Value::deserialize(d)? {
        serde_json::Value::String(s) => Ok(s),
        v => Ok(v.to_string()),
    }
}

#[derive(Deserialize)]
struct Reply {
    samples: Vec<Found>,
}

/// Why asking failed, as shown to the user.
pub fn not_found_message(program: &str) -> String {
    if program == "claude" {
        "Find samples uses the Claude Code CLI, but `claude` was not found on PATH. Install Claude Code and sign in \
         (run `claude` once), or point the `ai.command` setting at another tool."
            .into()
    } else {
        format!("Find samples: `{program}` (the `ai.command` setting) was not found on PATH")
    }
}

/// Run `argv` with the prompt on stdin and return its stdout.
pub async fn ask(argv: &[String], prompt: &str) -> Result<String, String> {
    let Some(program) = argv.first().filter(|p| !p.trim().is_empty()) else {
        return Err("Find samples: the `ai.command` setting is empty".into());
    };
    let cwd = std::env::temp_dir();
    let path = std::env::var_os("PATH");
    let pathext = std::env::var_os("PATHEXT");
    let exe = adv_core::run::resolve_program(program, &cwd, path.as_deref(), pathext.as_deref())
        .ok_or_else(|| not_found_message(program))?;
    let args: Vec<String> = argv[1..].iter().map(|a| a.replace("{schema}", SCHEMA)).collect();
    let mut cmd = tokio::process::Command::new(&exe);
    // A neutral directory: no project instructions (CLAUDE.md etc.) get picked up.
    cmd.args(&args)
        .current_dir(&cwd)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    let mut child = cmd.spawn().map_err(|e| format!("Find samples: could not start `{program}`: {e}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(prompt.as_bytes()).await.map_err(|e| format!("Find samples: writing to `{program}`: {e}"))?;
    }
    let out = match tokio::time::timeout(TIMEOUT, child.wait_with_output()).await {
        Ok(r) => r.map_err(|e| format!("Find samples: `{program}`: {e}"))?,
        Err(_) => return Err(format!("Find samples: `{program}` did not answer within {}s", TIMEOUT.as_secs())),
    };
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    if !out.status.success() {
        // Claude Code reports most failures (not logged in, ...) in its JSON envelope.
        if let Some(msg) = envelope_error(&stdout) {
            return Err(claude_error(program, &msg));
        }
        let stderr = String::from_utf8_lossy(&out.stderr);
        let detail = tail(if stderr.trim().is_empty() { &stdout } else { &stderr });
        return Err(claude_error(program, &format!("exited with {}: {detail}", out.status)));
    }
    Ok(stdout)
}

fn claude_error(program: &str, msg: &str) -> String {
    let lower = msg.to_lowercase();
    let hint = if program == "claude"
        && ["log in", "login", "auth", "api key", "credential"].iter().any(|w| lower.contains(w))
    {
        " (run `claude` in a terminal and sign in)"
    } else {
        ""
    };
    format!("Find samples: `{program}` {msg}{hint}")
}

fn tail(s: &str) -> String {
    let s = s.trim();
    let start = s.char_indices().rev().nth(400).map(|(i, _)| i).unwrap_or(0);
    s[start..].to_string()
}

fn envelope_error(stdout: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(stdout.trim()).ok()?;
    if v.get("is_error").and_then(|e| e.as_bool()) == Some(true) {
        let msg = v.get("result").and_then(|r| r.as_str()).unwrap_or("reported an error");
        return Some(msg.to_string());
    }
    None
}

/// Parse the command's output: Claude Code's JSON envelope (`structured_output`, else `result`
/// holding the JSON), or the answer JSON itself, possibly inside a ``` fence or other text.
pub fn parse_reply(stdout: &str) -> Result<Vec<Found>, String> {
    let bad = |why: &str| format!("Find samples: unexpected answer ({why}): {}", tail(stdout));
    if let Some(msg) = envelope_error(stdout) {
        return Err(claude_error("claude", &msg));
    }
    let value: Option<serde_json::Value> = serde_json::from_str(stdout.trim()).ok();
    let inner = match &value {
        Some(v) if v.get("samples").is_some() => v.clone(),
        Some(v) if v.get("structured_output").is_some_and(|s| !s.is_null()) => v["structured_output"].clone(),
        Some(v) if v.get("result").is_some_and(|r| r.is_string()) => {
            embedded_json(v["result"].as_str().unwrap_or_default()).ok_or_else(|| bad("no JSON in the result"))?
        }
        _ => embedded_json(stdout).ok_or_else(|| bad("no JSON"))?,
    };
    serde_json::from_value::<Reply>(inner).map(|r| r.samples).map_err(|e| bad(&e.to_string()))
}

/// The outermost `{...}` in `text` that parses as JSON.
fn embedded_json(text: &str) -> Option<serde_json::Value> {
    let start = text.find('{')?;
    let end = text.rfind('}')?;
    (end > start).then(|| serde_json::from_str(&text[start..=end]).ok()).flatten()
}

/// Squeeze text for "does it occur in the page" checks: no whitespace and no commas, so a
/// reformatted list still matches but changed content does not.
fn squeeze(s: &str) -> String {
    s.chars().filter(|c| !c.is_whitespace() && *c != ',').collect()
}

/// Keep what the page supports: inputs whose every line occurs in the description, answers for
/// parts the description has. A sample with an answer the model worked out (or one that is not
/// on the page) gets [`SampleSource::AiDerived`], else `Ai`. Returns the samples and how many
/// suggestions were dropped.
pub fn validate(found: Vec<Found>, desc: &PuzzleDescription) -> (Vec<Sample>, usize) {
    let page = squeeze(&desc.parts.iter().map(|p| p.doc.plain_text()).collect::<Vec<_>>().join("\n"));
    let parts: Vec<u8> = desc.parts.iter().map(|p| p.part).collect();
    let mut out: Vec<Sample> = Vec::new();
    let mut dropped = 0;
    for f in found {
        let input = f.input.replace("\r\n", "\n");
        // Every line must come from the page: reformatted or combined examples pass, invented
        // ones do not.
        let lines: Vec<String> = input.lines().map(squeeze).filter(|l| !l.is_empty()).collect();
        if lines.is_empty() || !lines.iter().all(|l| page.contains(l.as_str())) {
            dropped += 1;
            continue;
        }
        let mut sample = Sample::new(format!("{}\n", input.trim_end_matches('\n')), SampleSource::Ai);
        for a in f.answers {
            let answer = a.answer.trim();
            if !parts.contains(&a.part) || answer.is_empty() {
                continue;
            }
            if a.derived || !page.contains(&squeeze(answer)) {
                sample.source = SampleSource::AiDerived;
            }
            sample = sample.with(a.part, answer);
        }
        if sample.expected.is_empty() {
            dropped += 1;
            continue;
        }
        // The same input twice: keep one, with every part's answer.
        if let Some(prev) = out.iter_mut().find(|s| s.hash() == sample.hash()) {
            for (p, a) in sample.expected {
                prev.expected.entry(p).or_insert(a);
            }
            if sample.source == SampleSource::AiDerived {
                prev.source = SampleSource::AiDerived;
            }
            continue;
        }
        out.push(sample);
    }
    (out, dropped)
}

#[cfg(test)]
mod tests {
    use super::*;
    use adv_core::provider::PartDescription;

    fn desc() -> PuzzleDescription {
        let para = |inlines: Vec<Inline>| Block::Para { inlines };
        let text = |t: &str| Inline::Text { text: t.into() };
        let code = |t: &str| Inline::Code { text: t.into() };
        let em = |t: &str| Inline::CodeEm { text: t.into() };
        PuzzleDescription {
            id: adv_core::PuzzleId::aoc(2099, 1),
            title: "Invented".into(),
            parts: vec![
                PartDescription {
                    part: 1,
                    doc: Doc {
                        blocks: vec![
                            para(vec![text("For example, "), code("+1, -2, +3"), text(" gives "), em("2"), text(".")]),
                            Block::Code { text: "ab\ncd\n".into() },
                            para(vec![text("That grid scores "), em("17"), text(".")]),
                        ],
                    },
                    answer: None,
                },
                PartDescription {
                    part: 2,
                    doc: Doc { blocks: vec![para(vec![text("Now the grid scores "), em("40"), text(".")])] },
                    answer: None,
                },
            ],
            samples: Default::default(),
            fetched_at: chrono::Utc::now(),
        }
    }

    #[test]
    fn prompt_marks_code_and_answers() {
        let p = prompt(&desc());
        assert!(p.contains("## Part 2"), "{p}");
        assert!(p.contains("`+1, -2, +3` gives **`2`**"), "{p}");
        assert!(p.contains("```\nab\ncd\n```"), "{p}");
    }

    #[test]
    fn parses_envelopes_and_bare_json() {
        let structured = r#"{"type":"result","is_error":false,"result":"x","structured_output":{"samples":[{"input":"ab","answers":[{"part":1,"answer":"3"}]}]}}"#;
        assert_eq!(parse_reply(structured).unwrap()[0].input, "ab");
        let in_result = r#"{"type":"result","is_error":false,"result":"```json\n{\"samples\":[{\"input\":\"q\",\"answers\":[{\"part\":2,\"answer\":7}]}]}\n```"}"#;
        let r = parse_reply(in_result).unwrap();
        assert_eq!((r[0].input.as_str(), r[0].answers[0].part, r[0].answers[0].answer.as_str()), ("q", 2, "7"));
        assert_eq!(parse_reply("Sure: {\"samples\": []}").unwrap(), vec![]);
        let err = parse_reply(r#"{"type":"result","is_error":true,"result":"Not logged in · Please run /login"}"#);
        assert!(err.unwrap_err().contains("sign in"));
        assert!(parse_reply("no json here").is_err());
    }

    #[test]
    fn validate_keeps_only_what_the_page_says() {
        let ans = |part: u8, answer: &str, derived: bool| FoundAnswer { part, answer: answer.into(), derived };
        let found = vec![
            // Reformatted inline list, stated answer.
            Found { input: "+1\n-2\n+3".into(), answers: vec![ans(1, "2", false)] },
            // Multi-line block, both parts; the part-3 answer is dropped.
            Found {
                input: "ab\ncd".into(),
                answers: vec![ans(1, "17", false), ans(2, "40", false), ans(3, "40", false)],
            },
            // Invented input: dropped.
            Found { input: "zz".into(), answers: vec![ans(1, "1", false)] },
            // A worked-out answer for lines combined from the page.
            Found { input: "cd\n+1, -2, +3".into(), answers: vec![ans(1, "5", true)] },
            // "Stated" but not on the page: counted as worked out.
            Found { input: "ab".into(), answers: vec![ans(2, "999", false)] },
            // No usable answer: dropped.
            Found { input: "cd".into(), answers: vec![ans(7, "1", false)] },
        ];
        let (samples, dropped) = validate(found, &desc());
        assert_eq!(dropped, 2);
        let got: Vec<(&str, SampleSource)> = samples.iter().map(|s| (s.input.as_str(), s.source)).collect();
        assert_eq!(
            got,
            vec![
                ("+1\n-2\n+3\n", SampleSource::Ai),
                ("ab\ncd\n", SampleSource::Ai),
                ("cd\n+1, -2, +3\n", SampleSource::AiDerived),
                ("ab\n", SampleSource::AiDerived),
            ]
        );
        assert_eq!((samples[1].expected_for(1), samples[1].expected_for(2)), (Some("17"), Some("40")));
        assert!(!samples[1].applies(3));
        assert_eq!(samples[2].expected_for(1), Some("5"));
    }
}

/// Live check against the real command: `ADV_AI_LIVE=<path to a cached description.html>
/// cargo test -p adv-app live_find_samples -- --ignored --nocapture`.
#[cfg(test)]
#[tokio::test]
#[ignore = "calls the real ai.command (default: claude)"]
async fn live_find_samples() {
    let path = std::env::var("ADV_AI_LIVE").expect("ADV_AI_LIVE=<description.html>");
    let html = std::fs::read_to_string(path).unwrap();
    let desc = adv_provider::aoc::parse::day_page(&adv_core::PuzzleId::aoc(2015, 1), &html).unwrap();
    let argv = adv_core::config::AiConfig::default().command;
    let stdout = ask(&argv, &prompt(&desc)).await.unwrap();
    let found = parse_reply(&stdout).unwrap();
    println!("found: {found:#?}");
    let (samples, dropped) = validate(found, &desc);
    println!("kept {} dropped {dropped}: {samples:#?}", samples.len());
    assert!(!samples.is_empty());
}
