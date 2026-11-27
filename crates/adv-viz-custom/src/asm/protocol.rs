//! Wire shapes of the `asm` kind: props, snapshot data and patch ops.
//!
//! These travel as opaque JSON inside the protocol's `view` / `snapshot` / `patch` messages
//! (see `GUIDE.md` in this crate for the JSON reference). The types derive both `Serialize` and
//! `Deserialize`, so a Rust emitter can build them instead of writing `json!` by hand.

use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The kind name.
pub const KIND: &str = "asm";

/// Ops treated as jumps when `props.jump_ops` is not given.
pub const DEFAULT_JUMP_OPS: &[&str] = &["jmp", "jnz", "jz", "jgz", "jie", "jio", "cpy"];

/// `view.props` of an `asm` view. Every field is optional; unknown fields are ignored.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AsmProps {
    /// Register display order. Registers not listed follow, in first-seen order.
    pub registers: Vec<String>,
    /// Number radix for register values and numeric output: 2, 8, 10 (default) or 16.
    pub radix: u32,
    /// Draw jump arrows (default `true`).
    pub arrows: bool,
    /// Ops (compared case-insensitively) whose numeric last argument is a jump offset.
    /// Default [`DEFAULT_JUMP_OPS`].
    pub jump_ops: Vec<String>,
    /// Unsigned numeric jump operands are absolute line numbers instead of relative offsets
    /// (default `false`). An operand with an explicit sign (`+3`, `-2`) is always relative.
    pub absolute_jumps: bool,
}

impl Default for AsmProps {
    fn default() -> Self {
        Self {
            registers: vec![],
            radix: 10,
            arrows: true,
            jump_ops: DEFAULT_JUMP_OPS.iter().map(|s| s.to_string()).collect(),
            absolute_jumps: false,
        }
    }
}

/// One program line in a snapshot: either source text, or a structured instruction.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ProgramLine {
    /// `"jnz a -2"`: the op is the first word; arguments are split on whitespace and commas.
    Text(String),
    /// `{"op": "jnz", "args": ["a", -2]}`. Arguments may be strings or numbers.
    Instr {
        op: String,
        #[serde(default)]
        args: Vec<Value>,
        /// The line's original text, when re-snapshotting an already modified program.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        original: Option<String>,
    },
}

/// `snapshot.data` of an `asm` view. Only `program` is required.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AsmSnapshot {
    pub program: Vec<ProgramLine>,
    /// Line about to execute (default 0). May be outside the program (e.g. after halting).
    #[serde(default)]
    pub pc: i64,
    /// Register values, in order.
    #[serde(default)]
    pub registers: IndexMap<String, i64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub output: Vec<Value>,
    /// Steps executed so far (default 0).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step: Option<u64>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub halted: bool,
    /// Per-line execution counts, to carry a heatmap across a re-snapshot. Padded or cut to
    /// the program length.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub counts: Option<Vec<u64>>,
}

/// One `patch` op of an `asm` view (tag `"op"`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum AsmOp {
    /// One instruction executed. `pc` is the line that executes **next**; `regs` holds the
    /// registers that changed (only those). The executed line — the previous `pc`, or
    /// `executed` when given — gets its execution count bumped. Clears the "changed" flags of
    /// the previous step and the "just edited" line.
    Step {
        pc: i64,
        #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
        regs: IndexMap<String, i64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        executed: Option<i64>,
    },
    /// Set one register outside a `step` (flags it changed).
    SetReg { name: String, value: i64 },
    /// Self-modification of `line`. Give `text` (re-parsed), or `opcode` and/or `args`. The line
    /// keeps its original text and counts as modified while its text differs from it.
    ///
    /// On the wire the new op word is `"opcode"`, because `"op"` is the patch op's own tag.
    Edit {
        line: usize,
        #[serde(default, rename = "opcode", skip_serializing_if = "Option::is_none")]
        op: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        args: Option<Vec<Value>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        text: Option<String>,
    },
    /// The program printed `value`.
    Out { value: Value },
    /// The program stopped.
    Halt {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reason: Option<String>,
    },
    /// Sticky style on `line` (`style: null` clears it).
    Mark { line: usize, style: Option<String> },
}

/// Display form of an argument value: strings as is, everything else as JSON.
pub fn arg_text(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

/// Split source text into `(op, args)`: words separated by whitespace or commas; anything after
/// a `;` is a comment.
pub fn parse_text(text: &str) -> (String, Vec<String>) {
    let code = text.split(';').next().unwrap_or("");
    let mut words = code.split(|c: char| c.is_whitespace() || c == ',').filter(|w| !w.is_empty());
    let op = words.next().unwrap_or("").to_string();
    (op, words.map(str::to_string).collect())
}

/// Parse an integer operand, accepting a leading `+`. Returns `(value, explicit_sign)`.
pub fn parse_int_arg(s: &str) -> Option<(i64, bool)> {
    let signed = s.starts_with('+') || s.starts_with('-');
    let body = s.strip_prefix('+').unwrap_or(s);
    body.parse::<i64>().ok().map(|v| (v, signed))
}
