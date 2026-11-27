//! Line codec and answer resolution.
//!
//! Rules (normative):
//! 1. stdout is split into lines (`\n`, trailing `\r` stripped).
//! 2. A line whose first non-whitespace char is `{` and which parses as a JSON object containing
//!    the key `"$adv"` is a protocol message. If it has the key but fails to deserialize, it is
//!    [`Line::Invalid`].
//! 3. Every other line is plain text ([`Line::Text`]).
//! 4. The answer is the value of the **last** `answer` message; if none was sent, it is the
//!    last non-empty plain-text line (trimmed). This makes `print(answer)` a valid solution.

use crate::message::Message;

#[derive(Debug, Clone, PartialEq)]
pub enum Line {
    Message(Message),
    Text(String),
    Invalid { line: String, error: String },
}

/// Classify one stdout line (without its newline).
pub fn parse_line(line: &str) -> Line {
    let line = line.strip_suffix('\r').unwrap_or(line);
    let trimmed = line.trim_start();
    if trimmed.starts_with('{')
        && let Ok(serde_json::Value::Object(map)) = serde_json::from_str::<serde_json::Value>(trimmed)
        && map.contains_key(crate::TAG)
    {
        return match serde_json::from_value::<Message>(serde_json::Value::Object(map)) {
            Ok(m) => Line::Message(m),
            Err(e) => Line::Invalid { line: line.to_string(), error: e.to_string() },
        };
    }
    Line::Text(line.to_string())
}

/// Encode a message as a single JSON line (no trailing newline).
pub fn encode(msg: &Message) -> String {
    serde_json::to_string(msg).expect("protocol messages always serialize")
}

/// Accumulates lines and resolves the final answer per the rules above.
#[derive(Debug, Default, Clone)]
pub struct OutputCollector {
    explicit: Option<String>,
    last_text: Option<String>,
}

impl OutputCollector {
    pub fn new() -> Self {
        Self::default()
    }

    /// Feed a parsed line; returns it back for further processing.
    pub fn observe<'a>(&mut self, line: &'a Line) -> &'a Line {
        match line {
            Line::Message(Message::Answer { value }) => self.explicit = Some(value.clone()),
            Line::Text(t) if !t.trim().is_empty() => self.last_text = Some(t.trim().to_string()),
            _ => {}
        }
        line
    }

    /// Parse and observe a raw line.
    pub fn push_raw(&mut self, raw: &str) -> Line {
        let l = parse_line(raw);
        self.observe(&l);
        l
    }

    pub fn answer(&self) -> Option<&str> {
        self.explicit.as_deref().or(self.last_text.as_deref())
    }

    /// True when the answer came from an explicit `answer` message.
    pub fn is_explicit(&self) -> bool {
        self.explicit.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::message::*;
    use serde_json::json;

    #[test]
    fn roundtrip_all_variants() {
        let msgs = vec![
            Message::hello("rust/0.1"),
            Message::Log { level: LogLevel::Warn, msg: "hi".into() },
            Message::Progress { done: 3, total: Some(10), label: None },
            Message::Value { name: "steps".into(), value: json!(5) },
            Message::View {
                id: "g".into(),
                kind: "grid".into(),
                title: Some("Map".into()),
                props: json!({"palette":{"#":"gray"}}),
            },
            Message::Snapshot { id: "g".into(), data: json!({"rows":["#.",".#"]}) },
            Message::Patch { id: "g".into(), ops: vec![json!({"op":"set","x":0,"y":0,"v":"."})] },
            Message::frame(Some("step 1".into())),
            Message::Layout {
                root: LayoutNode::Split {
                    split: SplitDir::Horizontal,
                    children: vec![LayoutNode::View { view: "g".into() }, LayoutNode::View { view: "a".into() }],
                    weights: vec![2.0, 1.0],
                },
            },
            Message::answer(42),
            Message::Error { msg: "boom".into() },
        ];
        for m in msgs {
            let line = encode(&m);
            assert!(!line.contains('\n'));
            assert_eq!(parse_line(&line), Line::Message(m));
        }
    }

    #[test]
    fn wire_format_is_stable() {
        assert_eq!(encode(&Message::answer("7")), r#"{"$adv":"answer","value":"7"}"#);
        assert_eq!(encode(&Message::frame(None)), r#"{"$adv":"frame"}"#);
        assert_eq!(
            parse_line(r#"{"$adv":"log","msg":"x"}"#),
            Line::Message(Message::Log { level: LogLevel::Info, msg: "x".into() })
        );
    }

    #[test]
    fn plain_and_invalid_lines() {
        assert_eq!(parse_line("1234"), Line::Text("1234".into()));
        assert_eq!(parse_line(r#"{"x":1}"#), Line::Text(r#"{"x":1}"#.into()));
        assert_eq!(parse_line("{not json"), Line::Text("{not json".into()));
        assert!(matches!(parse_line(r#"{"$adv":"nope"}"#), Line::Invalid { .. }));
        assert_eq!(parse_line("abc\r"), Line::Text("abc".into()));
    }

    #[test]
    fn answer_resolution() {
        let mut c = OutputCollector::new();
        c.push_raw("debug stuff");
        c.push_raw("  99  ");
        c.push_raw("");
        assert_eq!(c.answer(), Some("99"));
        assert!(!c.is_explicit());
        c.push_raw(r#"{"$adv":"answer","value":"7"}"#);
        c.push_raw("trailing text");
        assert_eq!(c.answer(), Some("7"));
        assert!(c.is_explicit());
        assert_eq!(OutputCollector::new().answer(), None);
    }
}
