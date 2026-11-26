//! Protocol messages emitted by solutions on stdout (one JSON object per line).

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// A single protocol message. Serialized with an internal `"$adv"` tag, e.g.
/// `{"$adv":"answer","value":"42"}`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "$adv", rename_all = "snake_case")]
pub enum Message {
    /// Optional handshake; SDKs send it first.
    Hello {
        protocol: u32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        sdk: Option<String>,
    },
    /// Free-form log line.
    Log {
        #[serde(default)]
        level: LogLevel,
        msg: String,
    },
    /// Progress indicator; `total` may be unknown.
    Progress {
        done: u64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        total: Option<u64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        label: Option<String>,
    },
    /// A named scalar the UI shows in a "watch" panel; latest value wins (per frame).
    Value { name: String, value: Value },
    /// Declare (or re-declare, resetting) a view. `kind` is a built-in primitive
    /// (see [`crate::views::kinds`]) or a custom renderer name.
    View {
        id: String,
        kind: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        title: Option<String>,
        #[serde(default, skip_serializing_if = "Value::is_null")]
        props: Value,
    },
    /// Replace a view's whole state. `data` schema depends on the view kind.
    Snapshot { id: String, data: Value },
    /// Incremental update. Each op is an object with an `"op"` field; schema depends on kind.
    Patch { id: String, ops: Vec<Value> },
    /// Step boundary: everything since the previous frame forms one timeline step.
    Frame {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        label: Option<String>,
    },
    /// Arrange views on screen.
    Layout { root: LayoutNode },
    /// The answer for the requested part. Always a string.
    Answer { value: String },
    /// A fatal or notable error reported by the solution.
    Error { msg: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum LogLevel {
    Trace,
    Debug,
    #[default]
    Info,
    Warn,
    Error,
}

/// Layout tree: either a leaf view or a split of children.
///
/// JSON: `{"view":"grid"}` or `{"split":"h","children":[...],"weights":[2,1]}`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum LayoutNode {
    View {
        view: String,
    },
    Split {
        split: SplitDir,
        children: Vec<LayoutNode>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        weights: Vec<f32>,
    },
}

/// `h` = children side by side (horizontal), `v` = stacked (vertical).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SplitDir {
    #[serde(rename = "h")]
    Horizontal,
    #[serde(rename = "v")]
    Vertical,
}

impl Message {
    pub fn answer(value: impl ToString) -> Self {
        Message::Answer { value: value.to_string() }
    }
    pub fn log(msg: impl Into<String>) -> Self {
        Message::Log { level: LogLevel::Info, msg: msg.into() }
    }
    pub fn frame(label: Option<String>) -> Self {
        Message::Frame { label }
    }
    pub fn hello(sdk: impl Into<String>) -> Self {
        Message::Hello { protocol: crate::PROTOCOL_VERSION, sdk: Some(sdk.into()) }
    }
}
