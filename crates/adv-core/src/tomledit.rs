//! Format-preserving edits of TOML files (comments, ordering and layout are kept), shared by the
//! configuration ([`crate::config`]) and solution manifest ([`crate::manifest`]) editors.
//!
//! Keys are dotted paths (`aoc.user_agent`, `run.env.PYTHONPATH`); every segment but the last
//! names a table, which is created (as a `[table]` section, or a dotted key inside an inline
//! table) when missing.

use toml_edit::{DocumentMut, Item, Table, Value};

/// How a raw (command-line) value is turned into a TOML value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValueKind {
    /// Taken verbatim as a string.
    Str,
    /// A filesystem path (absolute, `~/...` or relative): taken verbatim as a string.
    Path,
    /// A non-negative integer.
    Int,
    /// A number (integer or decimal).
    Float,
    /// A list of strings: a TOML array (`["a", "b"]`), else the words of the value
    /// (`python main.py` → `["python", "main.py"]`).
    StrList,
    /// A list of paths: a TOML array, else a one-element list with the value verbatim (paths may
    /// contain spaces).
    PathList,
}

impl ValueKind {
    pub fn describe(self) -> &'static str {
        match self {
            ValueKind::Str => "string",
            ValueKind::Path => "path",
            ValueKind::Int => "integer",
            ValueKind::Float => "number",
            ValueKind::StrList => "list of strings",
            ValueKind::PathList => "list of paths",
        }
    }

    /// Parse `raw` as this kind.
    pub fn parse(self, raw: &str) -> Result<Value, String> {
        match self {
            ValueKind::Str | ValueKind::Path => Ok(Value::from(raw)),
            ValueKind::Int => {
                raw.trim().parse::<i64>().map(Value::from).map_err(|_| format!("{raw:?} is not an integer"))
            }
            ValueKind::Float => match raw.trim().parse::<i64>() {
                Ok(i) => Ok(Value::from(i as f64)),
                Err(_) => raw.trim().parse::<f64>().map(Value::from).map_err(|_| format!("{raw:?} is not a number")),
            },
            ValueKind::StrList | ValueKind::PathList => {
                let t = raw.trim();
                if t.starts_with('[') {
                    let v: Value = t.parse().map_err(|e| format!("{raw:?} is not a TOML array: {e}"))?;
                    match v.as_array() {
                        Some(a) if a.iter().all(|x| x.is_str()) => Ok(v),
                        _ => Err(format!("{raw:?} must be an array of strings")),
                    }
                } else if self == ValueKind::StrList {
                    Ok(Value::Array(t.split_whitespace().collect()))
                } else {
                    Ok(Value::Array(std::iter::once(raw).collect()))
                }
            }
        }
    }
}

/// Parse a document; an empty or missing file is an empty document.
pub fn parse_doc(text: &str, path_for_errors: &str) -> Result<DocumentMut, String> {
    text.parse::<DocumentMut>().map_err(|e| format!("{path_for_errors}: {}", e.to_string().trim_end()))
}

fn segments(key: &str) -> Result<Vec<&str>, String> {
    let segs: Vec<&str> = key.split('.').map(str::trim).collect();
    if segs.iter().any(|s| s.is_empty()) {
        return Err(format!("invalid key {key:?}"));
    }
    Ok(segs)
}

/// The item at `key`, if present.
pub fn get<'a>(doc: &'a DocumentMut, key: &str) -> Option<&'a Item> {
    let mut item = doc.as_item();
    for seg in segments(key).ok()? {
        item = item.as_table_like()?.get(seg)?;
    }
    Some(item)
}

/// Set `key` to `value`, creating parent tables as needed. The value keeps the formatting of the
/// value it replaces (its comments and surrounding space).
pub fn set(doc: &mut DocumentMut, key: &str, value: Value) -> Result<(), String> {
    let segs = segments(key)?;
    let (last, parents) = segs.split_last().expect("at least one segment");
    let mut table = doc.as_table_mut() as &mut dyn toml_edit::TableLike;
    let mut walked = String::new();
    for seg in parents {
        if !walked.is_empty() {
            walked.push('.');
        }
        walked.push_str(seg);
        if table.get(seg).is_none() {
            // Implicit: no `[a]` header is written for a table that only holds sub-tables.
            let mut t = Table::new();
            t.set_implicit(true);
            table.insert(seg, Item::Table(t));
        }
        table =
            table.get_mut(seg).and_then(Item::as_table_like_mut).ok_or_else(|| format!("`{walked}` is not a table"))?;
    }
    match table.get_mut(last) {
        Some(Item::Value(old)) => {
            let decor = old.decor().clone();
            *old = value;
            *old.decor_mut() = decor;
        }
        Some(Item::Table(_)) | Some(Item::ArrayOfTables(_)) => return Err(format!("`{key}` is a table, not a value")),
        _ => {
            table.insert(last, Item::Value(value));
        }
    }
    Ok(())
}

/// Remove `key`; parent tables left empty by the removal are removed too. Returns whether the key
/// was present.
pub fn remove(doc: &mut DocumentMut, key: &str) -> Result<bool, String> {
    let segs = segments(key)?;
    fn go(table: &mut dyn toml_edit::TableLike, segs: &[&str]) -> bool {
        match segs {
            [] => false,
            [last] => table.remove(last).is_some(),
            [first, rest @ ..] => {
                let Some(child) = table.get_mut(first).and_then(Item::as_table_like_mut) else { return false };
                let removed = go(child, rest);
                if removed && child.is_empty() {
                    table.remove(first);
                }
                removed
            }
        }
    }
    Ok(go(doc.as_table_mut(), &segs))
}

/// The value at `key` as an array of strings (`None` when absent or not such an array).
pub fn get_str_list(doc: &DocumentMut, key: &str) -> Option<Vec<String>> {
    get(doc, key)?.as_array().map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect())
}

/// Every leaf key of a parsed table, dotted (`aoc.user_agent`); arrays are leaves.
pub fn leaf_keys(table: &toml::Table) -> Vec<String> {
    fn go(prefix: &str, t: &toml::Table, out: &mut Vec<String>) {
        for (k, v) in t {
            let key = if prefix.is_empty() { k.clone() } else { format!("{prefix}.{k}") };
            match v {
                toml::Value::Table(sub) => go(&key, sub, out),
                _ => out.push(key),
            }
        }
    }
    let mut out = Vec::new();
    go("", table, &mut out);
    out
}

/// The value at a dotted `key` of a parsed table.
pub fn lookup<'a>(table: &'a toml::Table, key: &str) -> Option<&'a toml::Value> {
    let mut segs = key.split('.');
    let mut v = table.get(segs.next()?)?;
    for s in segs {
        v = v.as_table()?.get(s)?;
    }
    Some(v)
}

/// Merge `over` into `base`: tables merge key by key, anything else (arrays too) is replaced.
pub fn deep_merge(base: &mut toml::Table, over: &toml::Table) {
    for (k, v) in over {
        match (base.get_mut(k), v) {
            (Some(toml::Value::Table(b)), toml::Value::Table(o)) => deep_merge(b, o),
            _ => {
                base.insert(k.clone(), v.clone());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_and_remove_keep_comments() {
        let mut doc =
            parse_doc("# top\nname = \"a\" # trailing\n\n[aoc]\n# keep me\nthrottle_secs = 3.0\n", "t").unwrap();
        set(&mut doc, "name", Value::from("b")).unwrap();
        set(&mut doc, "aoc.user_agent", Value::from("ua")).unwrap();
        set(&mut doc, "run.env.X", Value::from("1")).unwrap();
        let text = doc.to_string();
        assert!(text.contains("# top") && text.contains("# keep me") && text.contains("# trailing"), "{text}");
        assert!(text.contains("name = \"b\""), "{text}");
        assert!(text.contains("user_agent = \"ua\""), "{text}");
        assert_eq!(get(&doc, "run.env.X").and_then(|i| i.as_str()), Some("1"));
        assert!(remove(&mut doc, "run.env.X").unwrap());
        assert!(get(&doc, "run").is_none(), "empty parents are removed");
        assert!(!remove(&mut doc, "nope.x").unwrap());
        assert!(set(&mut doc, "name.x", Value::from(1)).is_err());
        assert!(set(&mut doc, "aoc", Value::from(1)).is_err());
        assert!(set(&mut doc, "a..b", Value::from(1)).is_err());
    }

    #[test]
    fn kinds() {
        assert_eq!(ValueKind::Int.parse("3").unwrap().as_integer(), Some(3));
        assert!(ValueKind::Int.parse("x").is_err());
        assert_eq!(ValueKind::Float.parse("2").unwrap().as_float(), Some(2.0));
        assert_eq!(ValueKind::Str.parse("12").unwrap().as_str(), Some("12"));
        let l = ValueKind::StrList.parse("python main.py").unwrap();
        assert_eq!(l.as_array().unwrap().len(), 2);
        let l = ValueKind::PathList.parse("C:/My Dir").unwrap();
        assert_eq!(l.as_array().unwrap().len(), 1);
        let l = ValueKind::PathList.parse(r#"["a", "b c"]"#).unwrap();
        assert_eq!(l.as_array().unwrap().len(), 2);
        assert!(ValueKind::StrList.parse("[1, 2]").is_err());
    }

    #[test]
    fn merge_and_leaves() {
        let mut a: toml::Table = toml::from_str("x = 1\nl = [1]\n[t]\na = 1\nb = 2").unwrap();
        let b: toml::Table = toml::from_str("l = [2, 3]\n[t]\nb = 3").unwrap();
        deep_merge(&mut a, &b);
        assert_eq!(lookup(&a, "t.a").unwrap().as_integer(), Some(1));
        assert_eq!(lookup(&a, "t.b").unwrap().as_integer(), Some(3));
        assert_eq!(lookup(&a, "l").unwrap().as_array().unwrap().len(), 2);
        let mut keys = leaf_keys(&a);
        keys.sort();
        assert_eq!(keys, ["l", "t.a", "t.b", "x"]);
    }
}
