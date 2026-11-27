//! Heuristic input-shape sniffing. **Contract; implementation WP 1a.**

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "shape", rename_all = "snake_case")]
pub enum InputShape {
    /// One line of text (possibly long).
    SingleLine { len: usize },
    /// Rectangular grid of digits.
    DigitGrid { width: usize, height: usize },
    /// Rectangular grid of characters.
    CharGrid { width: usize, height: usize },
    /// Every line is whitespace/comma separated integers; `per_line` if constant.
    NumberRows { rows: usize, per_line: Option<usize> },
    /// Blank-line separated sections, each with its own shape.
    Sections { parts: Vec<InputShape> },
    /// Lines share a common pattern, e.g. `"{} -> {}"` (numbers and words replaced by `{}`).
    Pattern { rows: usize, pattern: String },
    /// Anything else.
    Lines { rows: usize },
}

impl InputShape {
    /// One-line human description, e.g. `"140×140 char grid"`. **WP 1a.**
    pub fn describe(&self) -> String {
        fn plural(n: usize, one: &str, many: &str) -> String {
            format!("{n} {}", if n == 1 { one } else { many })
        }
        match self {
            InputShape::SingleLine { len } => {
                format!("single line, {}", plural(*len, "char", "chars"))
            }
            InputShape::DigitGrid { width, height } => format!("{width}×{height} digit grid"),
            InputShape::CharGrid { width, height } => format!("{width}×{height} char grid"),
            InputShape::NumberRows { rows, per_line: Some(n) } => {
                format!("{} of {}", plural(*rows, "row", "rows"), plural(*n, "number", "numbers"))
            }
            InputShape::NumberRows { rows, per_line: None } => {
                format!("{} of numbers (varying count)", plural(*rows, "row", "rows"))
            }
            InputShape::Sections { parts } => {
                let inner: Vec<String> = parts.iter().map(InputShape::describe).collect();
                format!("{}: {}", plural(parts.len(), "section", "sections"), inner.join("; "))
            }
            InputShape::Pattern { rows, pattern } => {
                format!("{} like `{pattern}`", plural(*rows, "line", "lines"))
            }
            InputShape::Lines { rows } => plural(*rows, "line", "lines"),
        }
    }
    /// Language-neutral kit hint id used by templates: `grid`, `digit_grid`, `int_rows`,
    /// `ints`, `sections`, `parse_lines`, `lines`. **WP 1a.**
    ///
    /// Number rows with a single row or a single number per row map to `ints`.
    pub fn hint(&self) -> &'static str {
        match self {
            InputShape::SingleLine { .. } | InputShape::Lines { .. } => "lines",
            InputShape::DigitGrid { .. } => "digit_grid",
            InputShape::CharGrid { .. } => "grid",
            InputShape::NumberRows { rows, per_line } => {
                if *rows == 1 || *per_line == Some(1) {
                    "ints"
                } else {
                    "int_rows"
                }
            }
            InputShape::Sections { .. } => "sections",
            InputShape::Pattern { .. } => "parse_lines",
        }
    }
}

/// Sniff an input. Must be fast on 1 MB inputs. **WP 1a.**
///
/// CRLF is accepted; leading/trailing blank lines are ignored. Heuristics, in order: blank-line
/// separated sections (each sniffed on its own); a single line (numbers → `NumberRows`); a
/// rectangular grid without whitespace (all digits → `DigitGrid`); integer rows; a shared line
/// pattern; plain lines. Single-pass per heuristic, no regexes.
pub fn sniff(input: &str) -> InputShape {
    let text = input.trim_start_matches(['\r', '\n']).trim_end_matches(['\r', '\n']);
    if text.is_empty() {
        return InputShape::Lines { rows: 0 };
    }
    let lines: Vec<&str> = text.split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l)).collect();
    let mut sections: Vec<&[&str]> = Vec::new();
    let mut start = 0;
    for (i, l) in lines.iter().enumerate() {
        if l.trim().is_empty() {
            if i > start {
                sections.push(&lines[start..i]);
            }
            start = i + 1;
        }
    }
    if start < lines.len() {
        sections.push(&lines[start..]);
    }
    if sections.len() > 1 {
        return InputShape::Sections { parts: sections.into_iter().map(sniff_lines).collect() };
    }
    sniff_lines(sections.first().copied().unwrap_or(&lines))
}

fn sniff_lines(lines: &[&str]) -> InputShape {
    if lines.len() == 1 {
        let line = lines[0];
        return match number_count(line) {
            Some(n) if n >= 2 => InputShape::NumberRows { rows: 1, per_line: Some(n) },
            _ => InputShape::SingleLine { len: line.chars().count() },
        };
    }
    let width = lines[0].len();
    let is_grid = width >= 2
        && lines.iter().all(|l| l.len() == width && l.is_ascii() && !l.bytes().any(|b| b.is_ascii_whitespace()));
    if is_grid {
        let digits = lines.iter().all(|l| l.bytes().all(|b| b.is_ascii_digit()));
        if digits {
            return InputShape::DigitGrid { width, height: lines.len() };
        }
        // Fixed-width records such as `47|53` are patterns, not grids.
        if let Some((pattern, true)) = common_pattern(lines) {
            return InputShape::Pattern { rows: lines.len(), pattern };
        }
        return InputShape::CharGrid { width, height: lines.len() };
    }
    let mut per_line: Option<Option<usize>> = None;
    let mut all_numbers = true;
    for l in lines {
        match number_count(l) {
            Some(n) if n > 0 => {
                per_line = Some(match per_line {
                    None => Some(n),
                    Some(Some(p)) if p == n => Some(n),
                    Some(_) => None,
                })
            }
            _ => {
                all_numbers = false;
                break;
            }
        }
    }
    if all_numbers {
        return InputShape::NumberRows { rows: lines.len(), per_line: per_line.flatten() };
    }
    if let Some((pattern, _)) = common_pattern(lines) {
        return InputShape::Pattern { rows: lines.len(), pattern };
    }
    InputShape::Lines { rows: lines.len() }
}

/// If the line consists only of integers separated by whitespace and/or commas, how many.
fn number_count(line: &str) -> Option<usize> {
    let mut n = 0;
    for tok in line.split(|c: char| c.is_whitespace() || c == ',').filter(|t| !t.is_empty()) {
        let digits = tok.strip_prefix(['-', '+']).unwrap_or(tok);
        if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        n += 1;
    }
    Some(n)
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Tok<'a> {
    Num,
    Word(&'a str),
    Lit(char),
}

/// Tokens of a line: integers (sign rule as in the kit's `ints`), alphabetic words, other chars.
fn tokenize(line: &str) -> Vec<Tok<'_>> {
    let mut out = Vec::new();
    let mut chars = line.char_indices().peekable();
    let mut prev_alnum = false;
    while let Some((i, c)) = chars.next() {
        let next_digit = chars.peek().is_some_and(|(_, n)| n.is_ascii_digit());
        if c.is_ascii_digit() || (c == '-' && !prev_alnum && next_digit) {
            while chars.peek().is_some_and(|(_, n)| n.is_ascii_digit()) {
                chars.next();
            }
            out.push(Tok::Num);
            prev_alnum = true;
        } else if c.is_alphabetic() {
            let mut end = i + c.len_utf8();
            while let Some(&(j, n)) = chars.peek() {
                if !n.is_alphabetic() {
                    break;
                }
                end = j + n.len_utf8();
                chars.next();
            }
            out.push(Tok::Word(&line[i..end]));
            prev_alnum = true;
        } else {
            out.push(Tok::Lit(c));
            prev_alnum = false;
        }
    }
    out
}

/// A pattern shared by every line, with numbers (and words that vary) replaced by `{}`.
/// Requires at least one placeholder and one non-whitespace literal. The flag says whether
/// any placeholder is a number.
fn common_pattern(lines: &[&str]) -> Option<(String, bool)> {
    let first = tokenize(lines[0]);
    if first.is_empty() || first.len() > 64 {
        return None;
    }
    let mut varying = vec![false; first.len()];
    for l in &lines[1..] {
        let toks = tokenize(l);
        if toks.len() != first.len() {
            return None;
        }
        for (i, (a, b)) in first.iter().zip(&toks).enumerate() {
            match (a, b) {
                (Tok::Num, Tok::Num) => {}
                (Tok::Word(x), Tok::Word(y)) => varying[i] |= x != y,
                (Tok::Lit(x), Tok::Lit(y)) if x == y => {}
                _ => return None,
            }
        }
    }
    let mut pattern = String::new();
    let (mut holes, mut literals) = (0, 0);
    for (t, var) in first.iter().zip(&varying) {
        match t {
            Tok::Num => {
                pattern.push_str("{}");
                holes += 1;
            }
            Tok::Word(_) if *var => {
                pattern.push_str("{}");
                holes += 1;
            }
            Tok::Word(w) => {
                pattern.push_str(w);
                literals += 1;
            }
            Tok::Lit(c) => {
                pattern.push(*c);
                if !c.is_whitespace() {
                    literals += 1;
                }
            }
        }
    }
    let has_num = first.contains(&Tok::Num);
    (holes > 0 && literals > 0).then_some((pattern, has_num))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grids() {
        let g = "#.#\n...\n.#.\n";
        assert_eq!(sniff(g), InputShape::CharGrid { width: 3, height: 3 });
        assert_eq!(sniff("123\r\n456\r\n"), InputShape::DigitGrid { width: 3, height: 2 });
        let big: String = (0..140).map(|_| ".".repeat(140) + "\n").collect();
        let s = sniff(&big);
        assert_eq!(s.describe(), "140×140 char grid");
        assert_eq!(s.hint(), "grid");
        assert_eq!(sniff("12\n34").hint(), "digit_grid");
    }

    #[test]
    fn numbers() {
        assert_eq!(sniff("3   4\n4   3\n2   5\n"), InputShape::NumberRows { rows: 3, per_line: Some(2) });
        assert_eq!(sniff("1 2 3\n4 5\n").hint(), "int_rows");
        assert_eq!(sniff("1 2 3\n4 5\n").describe(), "2 rows of numbers (varying count)");
        assert_eq!(sniff("100\n2\n-30\n"), InputShape::NumberRows { rows: 3, per_line: Some(1) });
        assert_eq!(sniff("100\n2\n-30\n").hint(), "ints");
        assert_eq!(sniff("3,4,3,1,2\n"), InputShape::NumberRows { rows: 1, per_line: Some(5) });
        assert_eq!(sniff("3,4,3,1,2").describe(), "1 row of 5 numbers");
    }

    #[test]
    fn single_lines_sections_patterns() {
        assert_eq!(sniff("2333133121414131402\n"), InputShape::SingleLine { len: 19 });
        assert_eq!(sniff("abc").hint(), "lines");
        let sec = sniff("47|53\n97|13\n\n75,47,61\n97,61,53,29\n");
        match &sec {
            InputShape::Sections { parts } => {
                assert_eq!(parts.len(), 2);
                assert_eq!(parts[0], InputShape::Pattern { rows: 2, pattern: "{}|{}".into() });
                assert_eq!(parts[1], InputShape::NumberRows { rows: 2, per_line: None });
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(sec.hint(), "sections");
        assert!(sec.describe().starts_with("2 sections: 2 lines like `{}|{}`"));
        assert_eq!(
            sniff("p=0,4 v=3,-3\np=6,3 v=-1,-3\n"),
            InputShape::Pattern { rows: 2, pattern: "p={},{} v={},{}".into() }
        );
        assert_eq!(
            sniff("1-3 a: abcde\n1-3 b: cdefg\n2-9 c: ccccccccc\n"),
            InputShape::Pattern { rows: 3, pattern: "{}-{} {}: {}".into() }
        );
        assert_eq!(sniff("move 1 from 2 to 3\nmove 10 from 7 to 1").hint(), "parse_lines");
        assert_eq!(sniff("turn on 1,2\ntoggle 3,4\n"), InputShape::Lines { rows: 2 });
        assert_eq!(sniff("abc\ndefgh\n"), InputShape::Lines { rows: 2 });
        assert_eq!(sniff(""), InputShape::Lines { rows: 0 });
        assert_eq!(sniff("\n\n"), InputShape::Lines { rows: 0 });
    }

    #[test]
    fn fast_on_large_inputs() {
        let line = "Sensor at x=2302110, y=2237242: closest beacon is at x=2000000, y=2000000\n";
        let big = line.repeat(1_100_000 / line.len());
        let t = std::time::Instant::now();
        let s = sniff(&big);
        assert!(matches!(s, InputShape::Pattern { .. }), "{s:?}");
        let grid: String = (0..1000).map(|_| "#.".repeat(500) + "\n").collect();
        assert_eq!(sniff(&grid), InputShape::CharGrid { width: 1000, height: 1000 });
        assert!(t.elapsed() < std::time::Duration::from_secs(2), "{:?}", t.elapsed());
    }
}
