//! scanf-style pattern parsing (KIT.md §1 "parse patterns").
//!
//! ```
//! use adv_sdk::kit::parse;
//! let p = parse("{name:w} can fly {speed:d} km/s", "Comet can fly 14 km/s").unwrap();
//! assert_eq!((p.str("name"), p.int("speed")), ("Comet", 14));
//! let p = parse("{:d},{:d}", "3,-4").unwrap();
//! let (x, y): (i64, i64) = (p.int(0), p.int(1));
//! # assert_eq!((x, y), (3, -4));
//! ```

use regex::Regex;
use serde_json::Value;
use std::cell::RefCell;
use std::collections::HashMap;
use std::fmt;
use std::rc::Rc;

/// One captured value.
#[derive(Debug, Clone, PartialEq)]
pub enum Val {
    Int(i64),
    Float(f64),
    Str(String),
}

impl Val {
    pub fn to_json(&self) -> Value {
        match self {
            Val::Int(i) => (*i).into(),
            Val::Float(f) => (*f).into(),
            Val::Str(s) => s.as_str().into(),
        }
    }
}

impl fmt::Display for Val {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Val::Int(i) => write!(f, "{i}"),
            Val::Float(x) => write!(f, "{x}"),
            Val::Str(s) => f.write_str(s),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Str,
    Int,
    Float,
    Word,
}

/// A compiled pattern. Compile once with [`Pattern::new`] when parsing in a loop (the free
/// [`parse`] function also caches compiled patterns per thread).
#[derive(Debug, Clone)]
pub struct Pattern {
    re: Regex,
    kinds: Vec<Kind>,
    names: Option<Rc<[String]>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PatternError(pub String);

impl fmt::Display for PatternError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "invalid parse pattern: {}", self.0)
    }
}
impl std::error::Error for PatternError {}

impl Pattern {
    pub fn new(pattern: &str) -> Result<Pattern, PatternError> {
        let mut re = String::from(r"\A(?s:");
        let mut kinds = vec![];
        let mut names: Vec<Option<String>> = vec![];
        let mut lit = String::new();
        let mut chars = pattern.chars().peekable();
        while let Some(c) = chars.next() {
            match c {
                '{' if chars.peek() == Some(&'{') => {
                    chars.next();
                    lit.push('{');
                }
                '}' if chars.peek() == Some(&'}') => {
                    chars.next();
                    lit.push('}');
                }
                '}' => return Err(PatternError(format!("unmatched '}}' in {pattern:?}"))),
                '{' => {
                    let mut spec = String::new();
                    loop {
                        match chars.next() {
                            Some('}') => break,
                            Some(c) => spec.push(c),
                            None => return Err(PatternError(format!("unclosed '{{' in {pattern:?}"))),
                        }
                    }
                    let (name, ty) = spec.split_once(':').unwrap_or((spec.as_str(), ""));
                    let kind = match ty {
                        "" => Kind::Str,
                        "d" => Kind::Int,
                        "f" => Kind::Float,
                        "w" => Kind::Word,
                        t => return Err(PatternError(format!("unknown type {t:?} in {{{spec}}}"))),
                    };
                    if !name.is_empty() && !name.chars().all(|c| c.is_alphanumeric() || c == '_') {
                        return Err(PatternError(format!("bad placeholder name {name:?}")));
                    }
                    re.push_str(&regex::escape(&lit));
                    lit.clear();
                    re.push_str(match kind {
                        Kind::Str => "(.*?)",
                        Kind::Int => r"(-?\d+)",
                        Kind::Float => r"(-?\d+(?:\.\d+)?)",
                        Kind::Word => r"(\S+)",
                    });
                    kinds.push(kind);
                    names.push((!name.is_empty()).then(|| name.to_string()));
                }
                c => lit.push(c),
            }
        }
        re.push_str(&regex::escape(&lit));
        re.push_str(r")\z");
        let named = names.iter().filter(|n| n.is_some()).count();
        let names = if named == 0 {
            None
        } else if named == names.len() {
            Some(names.into_iter().map(Option::unwrap).collect::<Vec<_>>().into())
        } else {
            return Err(PatternError(format!("mixes named and unnamed placeholders: {pattern:?}")));
        };
        let re = Regex::new(&re).map_err(|e| PatternError(e.to_string()))?;
        Ok(Pattern { re, kinds, names })
    }

    /// Match the **whole** string; `None` if it doesn't match.
    pub fn parse(&self, s: &str) -> Option<Parsed> {
        let caps = self.re.captures(s)?;
        let mut vals = Vec::with_capacity(self.kinds.len());
        for (i, k) in self.kinds.iter().enumerate() {
            let m = caps.get(i + 1).map_or("", |m| m.as_str());
            vals.push(match k {
                Kind::Int => Val::Int(m.parse().ok()?),
                Kind::Float => Val::Float(m.parse().ok()?),
                Kind::Str | Kind::Word => Val::Str(m.to_string()),
            });
        }
        Some(Parsed { names: self.names.clone(), vals })
    }

    /// [`Pattern::parse`] per line of [`super::lines`].
    pub fn parse_lines(&self, text: &str) -> Vec<Option<Parsed>> {
        super::lines(text).into_iter().map(|l| self.parse(l)).collect()
    }
}

/// Key for [`Parsed`] getters: a position (`usize`) or a placeholder name (`&str`).
pub trait Key {
    fn index(&self, p: &Parsed) -> Option<usize>;
}
impl Key for usize {
    fn index(&self, p: &Parsed) -> Option<usize> {
        (*self < p.vals.len()).then_some(*self)
    }
}
impl Key for &str {
    fn index(&self, p: &Parsed) -> Option<usize> {
        p.names.as_ref()?.iter().position(|n| n == self)
    }
}

/// The values captured by one successful [`parse`]. Typed getters take a position or a name and
/// panic with a clear message when the key is missing or the value cannot be converted.
#[derive(Debug, Clone, PartialEq)]
pub struct Parsed {
    names: Option<Rc<[String]>>,
    vals: Vec<Val>,
}

impl Parsed {
    pub fn len(&self) -> usize {
        self.vals.len()
    }
    pub fn is_empty(&self) -> bool {
        self.vals.is_empty()
    }
    /// True for patterns with named placeholders.
    pub fn is_named(&self) -> bool {
        self.names.is_some()
    }
    pub fn names(&self) -> &[String] {
        self.names.as_deref().unwrap_or(&[])
    }
    pub fn values(&self) -> &[Val] {
        &self.vals
    }
    pub fn try_get(&self, k: impl Key) -> Option<&Val> {
        k.index(self).map(|i| &self.vals[i])
    }
    pub fn get(&self, k: impl Key + fmt::Debug) -> &Val {
        let i = k.index(self).unwrap_or_else(|| panic!("parsed value has no key {k:?}"));
        &self.vals[i]
    }
    /// The value as `i64` (strings are parsed, floats must be integral).
    pub fn int(&self, k: impl Key + fmt::Debug) -> i64 {
        match self.get(&k) {
            Val::Int(i) => *i,
            Val::Float(f) if f.fract() == 0.0 => *f as i64,
            Val::Str(s) => s.trim().parse().unwrap_or_else(|_| panic!("parsed value {k:?} = {s:?} is not an int")),
            v => panic!("parsed value {k:?} = {v} is not an int"),
        }
    }
    pub fn usize(&self, k: impl Key + fmt::Debug) -> usize {
        let v = self.int(&k);
        usize::try_from(v).unwrap_or_else(|_| panic!("parsed value {k:?} = {v} is negative"))
    }
    pub fn float(&self, k: impl Key + fmt::Debug) -> f64 {
        match self.get(&k) {
            Val::Int(i) => *i as f64,
            Val::Float(f) => *f,
            Val::Str(s) => s.trim().parse().unwrap_or_else(|_| panic!("parsed value {k:?} = {s:?} is not a float")),
        }
    }
    /// The value as text (numbers are not re-formatted: use [`Val`]'s `Display` for that).
    pub fn str(&self, k: impl Key + fmt::Debug) -> &str {
        match self.get(&k) {
            Val::Str(s) => s,
            v => panic!("parsed value {k:?} = {v} is not a string"),
        }
    }
    /// First char of a string value.
    pub fn char(&self, k: impl Key + fmt::Debug) -> char {
        self.str(&k).chars().next().unwrap_or_else(|| panic!("parsed value {k:?} is empty"))
    }
    /// A list (unnamed) or an object (named) of the values.
    pub fn to_json(&self) -> Value {
        match &self.names {
            None => Value::Array(self.vals.iter().map(Val::to_json).collect()),
            Some(n) => Value::Object(n.iter().cloned().zip(self.vals.iter().map(Val::to_json)).collect()),
        }
    }
}

impl<K: Key> Key for &K {
    fn index(&self, p: &Parsed) -> Option<usize> {
        (*self).index(p)
    }
}

thread_local! {
    static CACHE: RefCell<HashMap<String, Rc<Pattern>>> = RefCell::new(HashMap::new());
}

fn compiled(pattern: &str) -> Rc<Pattern> {
    CACHE.with(|c| {
        if let Some(p) = c.borrow().get(pattern) {
            return p.clone();
        }
        let p = Rc::new(Pattern::new(pattern).unwrap_or_else(|e| panic!("{e}")));
        c.borrow_mut().insert(pattern.to_string(), p.clone());
        p
    })
}

/// Parse `s` with `pattern` (whole-string match). Panics on an invalid pattern; see [`Pattern`]
/// for a fallible, reusable version.
pub fn parse(pattern: &str, s: &str) -> Option<Parsed> {
    compiled(pattern).parse(s)
}

/// [`parse`] applied to each of `lines(text)`.
pub fn parse_lines(pattern: &str, text: &str) -> Vec<Option<Parsed>> {
    compiled(pattern).parse_lines(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patterns() {
        assert_eq!(
            parse("{} bags contain {}.", "light red bags contain 1 bright white bag.").unwrap().str(1),
            "1 bright white bag"
        );
        assert_eq!(parse("{{{:f}}}", "{-1.25}").unwrap().float(0), -1.25);
        assert!(parse("{:d}", "12 apples").is_none());
        assert_eq!(parse("({:d}+{:d})*", "(1+2)*").unwrap().int(1), 2);
        assert!(Pattern::new("{a} {}").is_err());
        assert!(Pattern::new("{:x}").is_err());
        assert!(Pattern::new("{").is_err());
        let p = parse("{n:d}-{name}", "5-x").unwrap();
        assert_eq!((p.int("n"), p.char("name"), p.usize(0)), (5, 'x', 5));
    }
}
