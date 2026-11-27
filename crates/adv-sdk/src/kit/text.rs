//! Input shaping: splitting and number extraction (KIT.md §1).

use super::grid::Grid;

/// Split on `\n`, strip one trailing `\r` per line, drop **trailing** empty lines.
pub fn lines(text: &str) -> Vec<&str> {
    let mut v: Vec<&str> = text.split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l)).collect();
    while v.last().is_some_and(|l| l.is_empty()) {
        v.pop();
    }
    v
}

/// Split on runs of blank lines; each block is its lines joined with `\n`. Empty blocks dropped.
pub fn blocks(text: &str) -> Vec<String> {
    let mut out = vec![];
    let mut cur: Vec<&str> = vec![];
    for l in lines(text) {
        if l.is_empty() {
            if !cur.is_empty() {
                out.push(cur.join("\n"));
                cur.clear();
            }
        } else {
            cur.push(l);
        }
    }
    if !cur.is_empty() {
        out.push(cur.join("\n"));
    }
    out
}

/// Alias of [`blocks`].
pub fn sections(text: &str) -> Vec<String> {
    blocks(text)
}

/// Split on any whitespace.
pub fn words(text: &str) -> Vec<&str> {
    text.split_whitespace().collect()
}

/// Unicode scalar values.
pub fn chars(s: &str) -> Vec<char> {
    s.chars().collect()
}

/// Number-looking substrings: `\d+` (optionally `\.\d+`), with a leading `-` included when the
/// char before it is not alphanumeric (or it starts the text).
fn number_spans(text: &str, float: bool, signed: bool) -> impl Iterator<Item = &str> {
    let b = text.as_bytes();
    let n = b.len();
    let mut i = 0;
    std::iter::from_fn(move || {
        while i < n && !b[i].is_ascii_digit() {
            i += 1;
        }
        if i >= n {
            return None;
        }
        let start = i;
        while i < n && b[i].is_ascii_digit() {
            i += 1;
        }
        if float && i + 1 < n && b[i] == b'.' && b[i + 1].is_ascii_digit() {
            i += 1;
            while i < n && b[i].is_ascii_digit() {
                i += 1;
            }
        }
        let mut s = start;
        if signed && start > 0 && b[start - 1] == b'-' {
            let prev = text[..start - 1].chars().next_back();
            if prev.is_none_or(|c| !c.is_alphanumeric()) {
                s = start - 1;
            }
        }
        Some(&text[s..i])
    })
}

fn to_i64(s: &str) -> i64 {
    s.parse().unwrap_or_else(|_| panic!("kit: integer {s:?} does not fit in i64"))
}

/// Every integer, with the sign rule described in KIT.md (`x=-3` → -3, `5-8` → 5, 8).
pub fn ints(text: &str) -> Vec<i64> {
    number_spans(text, false, true).map(to_i64).collect()
}

/// Every `\d+` (signs ignored).
pub fn uints(text: &str) -> Vec<i64> {
    number_spans(text, false, false).map(to_i64).collect()
}

/// Like [`ints`] but also matches `\d+\.\d+`.
pub fn floats(text: &str) -> Vec<f64> {
    number_spans(text, true, true).map(|s| s.parse().expect("matched float")).collect()
}

/// [`ints`] per line of [`lines`]; empty lines give `[]`.
pub fn int_rows(text: &str) -> Vec<Vec<i64>> {
    lines(text).into_iter().map(ints).collect()
}

/// Char grid; short rows are padded with `' '`.
pub fn grid(text: &str) -> Grid<char> {
    Grid::parse_with(text, |c| c)
}

/// Digit grid; non-digits (and padding) become `-1`.
pub fn digit_grid(text: &str) -> Grid<i64> {
    Grid::parse_with(text, |c| c.to_digit(10).map_or(-1, |d| d as i64))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers() {
        assert_eq!(ints("p=-3,4 v=10,-25"), [-3, 4, 10, -25]);
        assert_eq!(ints("5-8 a-1 x 1--2"), [5, 8, 1, 1, -2]);
        assert_eq!(ints("é-4"), [4]);
        assert_eq!(uints("-3"), [3]);
        assert_eq!(floats("1.5 -2 x=-0.25 3."), [1.5, -2.0, -0.25, 3.0]);
    }

    #[test]
    fn splitting() {
        assert_eq!(lines("a\r\n\r\nb\r\n\n\n"), ["a", "", "b"]);
        assert!(lines("").is_empty());
        assert_eq!(blocks("\n\nx\n\n y\n"), ["x", " y"]);
    }
}
