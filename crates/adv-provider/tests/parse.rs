//! Parser tests against handcrafted fixtures (invented puzzles; no real AoC text).

use adv_core::PuzzleId;
use adv_core::doc::{Block, Inline};
use adv_core::provider::{Hint, ProviderError, SubmitOutcome};
use adv_core::samples::SampleSource;
use adv_provider::aoc::parse;
use std::time::Duration;

const DAY_BOTH: &str = include_str!("fixtures/day_both.html");
const DAY_PART1: &str = include_str!("fixtures/day_part1.html");
const DAY_P2_NEW: &str = include_str!("fixtures/day_part2_new_sample.html");
const LOGGED_OUT: &str = include_str!("fixtures/day_logged_out.html");
const CALENDAR: &str = include_str!("fixtures/calendar.html");

fn text(s: &str) -> Inline {
    Inline::Text { text: s.into() }
}

#[test]
fn day_page_title_parts_and_answers() {
    let d = parse::day_page(&PuzzleId::aoc(2015, 1), DAY_BOTH).unwrap();
    assert_eq!(d.title, "Counting Sheep");
    assert_eq!(d.parts.len(), 2);
    assert_eq!(d.parts[0].part, 1);
    assert_eq!(d.parts[0].answer.as_deref(), Some("4321"));
    assert_eq!(d.parts[1].part, 2);
    assert_eq!(d.parts[1].answer.as_deref(), Some("8642"));
    assert_eq!(d.samples.samples.len(), 1);
}

#[test]
fn day_page_part1_only_has_no_answer() {
    let d = parse::day_page(&PuzzleId::aoc(2015, 2), DAY_PART1).unwrap();
    assert_eq!(d.title, "Woolly Arithmetic");
    assert_eq!(d.parts.len(), 1);
    assert_eq!(d.parts[0].answer, None);
}

#[test]
fn day_page_without_article_is_parse_error() {
    let err = parse::day_page(&PuzzleId::aoc(2015, 1), "<html><body><p>nothing</p></body></html>").unwrap_err();
    assert!(matches!(err, ProviderError::Parse(_)));
}

#[test]
fn article_to_doc_maps_elements() {
    let d = parse::day_page_with_base(&PuzzleId::aoc(2015, 1), DAY_BOTH, "https://aoc.test/2015/day/1").unwrap();
    let b = &d.parts[0].doc.blocks;
    assert_eq!(b[0], Block::Heading { level: 2, inlines: vec![text("--- Day 1: Counting Sheep ---")] });
    // Whitespace (including the newline inside the paragraph) is collapsed; <em> → Em.
    assert_eq!(
        b[1],
        Block::Para {
            inlines: vec![
                text("The shepherd cannot sleep. He counts sheep, but some of the sheep are actually "),
                Inline::Em { text: "goats".into() },
                text("."),
            ]
        }
    );
    // Links: root-relative, absolute and path-relative.
    assert_eq!(
        b[2],
        Block::Para {
            inlines: vec![
                text("Each line of the tally names a pen. See the "),
                Inline::Link { text: "about page".into(), url: "https://aoc.test/2015/about".into() },
                text(" or "),
                Inline::Link { text: "sheep facts".into(), url: "https://sheep.invalid/facts".into() },
                text(" or "),
                Inline::Link { text: "tomorrow".into(), url: "https://aoc.test/2015/day/2".into() },
                text("."),
            ]
        }
    );
    assert_eq!(b[3], Block::Code { text: "A decoy block before the sample.\n".into() });
    assert_eq!(b[5], Block::Code { text: "pen A: 3 < 5\npen B: sheep & goats\npen C: 7 -> 2\n".into() });
    assert_eq!(
        b[7],
        Block::List {
            ordered: false,
            items: vec![
                vec![text("Pen A has "), Inline::Code { text: "3".into() }, text(" animals.")],
                vec![text("Pen B has "), Inline::Em { text: "none".into() }, text(".")],
            ]
        }
    );
    assert_eq!(
        b[8],
        Block::Para {
            inlines: vec![text("So the answer for this tally is "), Inline::CodeEm { text: "12".into() }, text(".")]
        }
    );
    // em > code is CodeEm too.
    let p2 = &d.parts[1].doc.blocks;
    assert!(matches!(&p2[1], Block::Para { inlines } if inlines.contains(&Inline::CodeEm { text: "24".into() })));
}

#[test]
fn article_to_doc_default_base_and_misc() {
    let d = parse::article_to_doc(
        r##"<article class="day-desc"><h2>--- Part Two ---</h2><p>See <a href="#part2">here</a> and <a href="/2020">2020</a>, <code>a<em>b</em>c</code>.</p><ol><li>one</li><li>two</li></ol><hr/></article>"##,
    );
    assert_eq!(d.blocks.len(), 4);
    assert_eq!(
        d.blocks[1],
        Block::Para {
            inlines: vec![
                text("See "),
                Inline::Link { text: "here".into(), url: "https://adventofcode.com#part2".into() },
                text(" and "),
                Inline::Link { text: "2020".into(), url: "https://adventofcode.com/2020".into() },
                text(", "),
                Inline::Code { text: "a".into() },
                Inline::CodeEm { text: "b".into() },
                Inline::Code { text: "c".into() },
                text("."),
            ]
        }
    );
    assert_eq!(d.blocks[2], Block::List { ordered: true, items: vec![vec![text("one")], vec![text("two")]] });
    assert_eq!(d.blocks[3], Block::Rule);
    assert!(d.plain_text().starts_with("--- Part Two ---"));
}

#[test]
fn resolve_url_cases() {
    let page = "https://aoc.test/2015/day/1";
    assert_eq!(parse::resolve_url("/2016", page), "https://aoc.test/2016");
    assert_eq!(parse::resolve_url("2/input", page), "https://aoc.test/2015/day/2/input");
    assert_eq!(parse::resolve_url("#part2", page), "https://aoc.test/2015/day/1#part2");
    assert_eq!(parse::resolve_url("//cdn.test/x", page), "https://cdn.test/x");
    assert_eq!(parse::resolve_url("http://o.test/", page), "http://o.test/");
    assert_eq!(parse::resolve_url("x", "http://127.0.0.1:9999"), "http://127.0.0.1:9999/x");
}

#[test]
fn samples_example_paragraph_entities_and_part2_reuse() {
    let d = parse::day_page(&PuzzleId::aoc(2015, 1), DAY_BOTH).unwrap();
    let s = &d.samples;
    assert_eq!(s.samples.len(), 1);
    // Not the decoy block (before the "example" paragraph); entities decoded; trailing newline kept.
    assert_eq!(s.samples[0].input, "pen A: 3 < 5\npen B: sheep & goats\npen C: 7 -> 2\n");
    // Last <code><em> outside <pre> — not the "2" or "99" emphasized inside code blocks.
    assert_eq!(s.samples[0].expected_for(1), Some("12"));
    assert_eq!(s.samples[0].source, SampleSource::Extracted);
    // Part 2 has no new sample: part 2's expected answer (<em><code>) is added to part 1's sample.
    assert_eq!(s.samples[0].expected_for(2), Some("24"));
}

#[test]
fn samples_fallback_to_first_pre_and_add_newline() {
    let d = parse::day_page(&PuzzleId::aoc(2015, 2), DAY_PART1).unwrap();
    assert_eq!(d.samples.samples.len(), 1);
    assert_eq!(d.samples.samples[0].input, "1 2 3\n4 5 6\n");
    assert_eq!(d.samples.samples[0].expected_for(1), Some("21"));
    assert!(d.samples.part_is_empty(2), "part 1 is never copied into part 2");
}

#[test]
fn samples_part2_new_example() {
    let d = parse::day_page(&PuzzleId::aoc(2015, 3), DAY_P2_NEW).unwrap();
    let p1 = d.samples.for_part(1);
    assert_eq!(p1.len(), 1);
    assert_eq!(p1[0].input, "|-|-|\n");
    assert_eq!(p1[0].expected.as_deref(), Some("3"));
    // "(the old fence again)" follows a paragraph about "the example above" → skipped.
    let p2 = d.samples.for_part(2);
    assert_eq!(p2.len(), 1);
    assert_eq!(p2[0].input, "|-|-|-|-|\n");
    assert_eq!(p2[0].expected.as_deref(), Some("5"));
}

/// `(input, expected map)` of every sample, for compact assertions.
fn rows(s: &adv_core::samples::SampleSet) -> Vec<(String, Vec<(u8, String)>)> {
    s.samples.iter().map(|s| (s.input.clone(), s.expected.iter().map(|(p, e)| (*p, e.clone())).collect())).collect()
}

fn row(input: &str, parts: &[(u8, &str)]) -> (String, Vec<(u8, String)>) {
    (input.to_string(), parts.iter().map(|(p, e)| (*p, e.to_string())).collect())
}

#[test]
fn samples_inline_list_items() {
    let d = parse::day_page(&PuzzleId::aoc(2015, 4), include_str!("fixtures/day_inline_examples.html")).unwrap();
    assert_eq!(
        rows(&d.samples),
        vec![
            // "`ab` and `ba` both ring `3`": two inputs; part 2 adds its answer to the same input.
            row("ab\n", &[(1, "3"), (2, "4")]),
            row("ba\n", &[(1, "3")]),
            row("aab\n", &[(1, "4")]),
            row("aba\n", &[(1, "4")]),
            row("baa\n", &[(1, "4")]),
            // The item's last emphasised code, not the intermediate one.
            row("bbb\n", &[(1, "6")]),
            // Nothing from the rules list (before any example), the per-line verdict (`abba` …
            // `bb`), or the list explaining the inline example `3x4` of its paragraph.
            row("aaaa\n", &[(2, "8")]),
        ]
    );
}

#[test]
fn samples_several_pre_each_with_answer_and_part2_refers_back() {
    let d = parse::day_page(&PuzzleId::aoc(2015, 5), include_str!("fixtures/day_multi_pre.html")).unwrap();
    assert_eq!(
        rows(&d.samples),
        vec![
            // Each block takes the answers before the next example (the last of them).
            row("A -> B\nB -> C\n", &[(1, "2"), (2, "4")]),
            row("A -> C\nC -> A\n", &[(1, "3"), (2, "6")]),
        ]
    );
}

#[test]
fn samples_state_dumps_are_not_samples() {
    let d = parse::day_page(&PuzzleId::aoc(2015, 6), include_str!("fixtures/day_state_dumps.html")).unwrap();
    // The later blocks show the example's state (no new "example" paragraph): one sample, whose
    // answer is the last one, not the intermediate `4`.
    assert_eq!(rows(&d.samples), vec![row(".#.\n...\n", &[(1, "6")])]);
}

#[test]
fn samples_2015_style_plain_numbers() {
    // Old pages give answers as plain `<code>` (no emphasis) in a list after "For example:".
    let art = "<article class=\"day-desc\"><h2>--- Day 1: X ---</h2><p>For example:</p><ul>\
               <li><code>((</code> and <code>(()(</code> both end on step <code>2</code>.</li>\
               <li><code>))</code> ends on step <code>-2</code> (below ground).</li>\
               <li><code>()</code> is <em>balanced</em>.</li>\
               <li>A crate <code>2x5</code> needs <code>2*5 = 10</code> nails plus <code>1</code> spare, for a total of <code>11</code>.</li>\
               <li><code>(()</code> takes <code>3</code> steps but ends on <code>1</code>.</li>\
               <li><code>1</code> becomes <code>100</code>.</li></ul></article>";
    let s = parse::extract_samples(&[art.to_string()]);
    assert_eq!(
        rows(&s),
        vec![
            row("((\n", &[(1, "2")]),
            row("(()(\n", &[(1, "2")]),
            row("))\n", &[(1, "-2")]),
            // The intermediate `2*5 = 10` is not an input; "a total of" picks the answer.
            row("2x5\n", &[(1, "11")]),
            // Ambiguous numbers (`3` … `1`) and transformation steps ("becomes") give nothing.
        ]
    );
}

#[test]
fn samples_ordinals_intro_answers_and_line_breaks() {
    let art = "<article class=\"day-desc\"><h2>--- Day 7: X ---</h2><p>For example:</p>\
               <pre><code>a-b\n</code></pre>\
               <p>Walking from <code>a</code> takes <code><em>1</em></code> step.</p><p>For example, this map takes <code><em>4</em></code> steps:</p>\
               <pre><code>a-b-c-d-e\n</code></pre>\
               <p>Here is a larger example:</p><pre><code>q\n</code></pre>\
               <p>In the third example, <code>q</code> alone takes <code><em>0</em></code> steps. <em>How far is <code>e</code>?</em></p>\
               <p>Here are more examples:</p><ul><li><code>x-y<br/>y-z</code> takes <code><em>2</em></code>.</li></ul></article>";
    let s = parse::extract_samples(&[art.to_string()]);
    assert_eq!(
        rows(&s),
        vec![
            row("a-b\n", &[(1, "1")]),
            // The answer in the paragraph introducing a block is that block's.
            row("a-b-c-d-e\n", &[(1, "4")]),
            // "In the third example" goes to the third block; a highlighted question is no answer.
            row("q\n", &[(1, "0")]),
            row("x-y\ny-z\n", &[(1, "2")]),
        ]
    );
}

#[test]
fn samples_none_without_pre() {
    let s = parse::extract_samples(&["<article class=\"day-desc\"><p>No example here.</p></article>".to_string()]);
    assert!(s.samples.is_empty());
    assert!(parse::extract_samples(&[]).samples.is_empty());
}

#[test]
fn calendar_stars_and_user() {
    let p = parse::calendar(2015, CALENDAR).unwrap();
    assert_eq!(p.set, 2015);
    assert_eq!(p.user.as_deref(), Some("Test Shepherd"));
    assert_eq!(p.stars.get(&1), Some(&2));
    assert_eq!(p.stars.get(&2), Some(&1));
    assert_eq!(p.stars.get(&3), Some(&0));
    assert_eq!(p.stars.get(&4), None, "locked days (no link) are absent");
}

#[test]
fn calendar_user_variants() {
    let page = |user: &str| format!("<html><body><header><div class=\"user\">{user}</div></header></body></html>");
    let p = parse::calendar(2020, &page("anonymous user #12345 <span class=\"star-count\">40*</span>")).unwrap();
    assert_eq!(p.user.as_deref(), Some("anonymous user #12345"));
    let p = parse::calendar(2020, &page("Ewe <a class=\"supporter-badge\">(AoC++)</a>")).unwrap();
    assert_eq!(p.user.as_deref(), Some("Ewe"));
    let p = parse::calendar(2020, "<html><body></body></html>").unwrap();
    assert_eq!(p.user, None);
    assert!(p.stars.is_empty());
}

#[test]
fn logged_in_detection() {
    assert!(parse::is_logged_in(DAY_BOTH));
    assert!(parse::is_logged_in(CALENDAR));
    assert!(!parse::is_logged_in(LOGGED_OUT));
    assert!(parse::is_logged_in("<a href=\"/x\">[Log Out]</a>"));
    assert!(parse::is_logged_in("<div class=\"user\">x</div>"));
    assert!(!parse::is_logged_in("<p>hello</p>"));
}

fn submit_page(body: &str) -> String {
    format!(
        "<!DOCTYPE html><html><head><title>Day 1 - Advent of Code 2015</title></head><body>\
         <header><div><nav><ul><li><a href=\"/2015/auth/logout\">[Log Out]</a></li></ul></nav>\
         <div class=\"user\">Test Shepherd</div></div></header>\
         <main>\n<article><p>{body}</p></article>\n</main></body></html>"
    )
}

#[test]
fn submit_correct() {
    let h = submit_page(
        "That's the right answer!  You are one gold star closer to dry socks. <a href=\"/2015/day/1#part2\">[Continue to Part Two]</a>",
    );
    assert_eq!(parse::submit_response(&h).unwrap(), SubmitOutcome::Correct);
}

#[test]
fn submit_wrong_variants() {
    let h = submit_page(
        "That's not the right answer; your answer is too high.  If you're stuck, try again later. Please wait one minute before trying again. <a href=\"/2015/day/1\">[Return to Day 1]</a>",
    );
    assert_eq!(
        parse::submit_response(&h).unwrap(),
        SubmitOutcome::Wrong { hint: Some(Hint::TooHigh), wait: Some(Duration::from_secs(60)) }
    );
    let h = submit_page(
        "That's not the right answer; your answer is too low. Because you have guessed incorrectly 6 times on this puzzle, please wait 5 minutes before trying again.",
    );
    assert_eq!(
        parse::submit_response(&h).unwrap(),
        SubmitOutcome::Wrong { hint: Some(Hint::TooLow), wait: Some(Duration::from_secs(300)) }
    );
    let h =
        submit_page("That\u{2019}s not the right answer. If you're stuck, please wait 30 seconds before trying again.");
    assert_eq!(
        parse::submit_response(&h).unwrap(),
        SubmitOutcome::Wrong { hint: None, wait: Some(Duration::from_secs(30)) }
    );
    let h = submit_page("That's not the right answer.");
    assert_eq!(parse::submit_response(&h).unwrap(), SubmitOutcome::Wrong { hint: None, wait: None });
}

#[test]
fn submit_rate_limited() {
    let h = submit_page(
        "You gave an answer too recently; you have to wait after submitting an answer before trying again.  You have 1m 23s left to wait. <a href=\"/2015/day/1\">[Return to Day 1]</a>",
    );
    assert_eq!(parse::submit_response(&h).unwrap(), SubmitOutcome::RateLimited { wait: Some(Duration::from_secs(83)) });
    let h = submit_page("You gave an answer too recently. You have 42s left to wait.");
    assert_eq!(parse::submit_response(&h).unwrap(), SubmitOutcome::RateLimited { wait: Some(Duration::from_secs(42)) });
    let h = submit_page("You gave an answer too recently.");
    assert_eq!(parse::submit_response(&h).unwrap(), SubmitOutcome::RateLimited { wait: None });
}

#[test]
fn submit_wrong_level() {
    let h = submit_page(
        "You don't seem to be solving the right level.  Did you already complete it? <a href=\"/2015/day/1\">[Return to Day 1]</a>",
    );
    assert_eq!(parse::submit_response(&h).unwrap(), SubmitOutcome::WrongLevel);
}

#[test]
fn submit_unknown_is_parse_error() {
    let h = submit_page("The sheep have eaten your answer.");
    assert!(matches!(parse::submit_response(&h), Err(ProviderError::Parse(_))));
}
