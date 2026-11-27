//! Renderer-neutral rich text, used for puzzle descriptions. **Contract (wave 0) — complete.**

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Doc {
    pub blocks: Vec<Block>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum Block {
    Heading {
        level: u8,
        inlines: Vec<Inline>,
    },
    Para {
        inlines: Vec<Inline>,
    },
    /// Preformatted block (sample inputs etc.). `emphasized` lines/spans are dropped; plain text.
    Code {
        text: String,
    },
    List {
        ordered: bool,
        items: Vec<Vec<Inline>>,
    },
    Rule,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum Inline {
    Text {
        text: String,
    },
    /// AoC uses `<em>` for key facts; `<em class="star">` too.
    Em {
        text: String,
    },
    Code {
        text: String,
    },
    /// Emphasized code, AoC's way of marking answers: `<code><em>…</em></code>`.
    CodeEm {
        text: String,
    },
    Link {
        text: String,
        url: String,
    },
}

impl Doc {
    /// Plain-text rendering (for CLI fallback and tests).
    pub fn plain_text(&self) -> String {
        fn inl(v: &[Inline], out: &mut String) {
            for i in v {
                match i {
                    Inline::Text { text }
                    | Inline::Em { text }
                    | Inline::Code { text }
                    | Inline::CodeEm { text }
                    | Inline::Link { text, .. } => out.push_str(text),
                }
            }
        }
        let mut out = String::new();
        for b in &self.blocks {
            match b {
                Block::Heading { inlines, .. } | Block::Para { inlines } => inl(inlines, &mut out),
                Block::Code { text } => out.push_str(text.trim_end_matches('\n')),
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
        out.trim_end().to_string()
    }
}
