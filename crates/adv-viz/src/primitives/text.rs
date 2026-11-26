use super::common::*;
use crate::{VizError, ViewState};
use adv_protocol::views::{TextData, TextOp, kinds};
use serde_json::{Value, json};

/// State of a `text` view: a single string (may contain newlines).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TextState {
    props: Value,
    text: String,
}

impl TextState {
    pub fn new(props: Value) -> Self {
        Self { props, text: String::new() }
    }
    pub fn text(&self) -> &str {
        &self.text
    }
    pub fn lines(&self) -> std::str::Lines<'_> {
        self.text.lines()
    }
    /// Raw props from the `view` message.
    pub fn props(&self) -> &Value {
        &self.props
    }
    pub fn to_json(&self) -> Value {
        json!({ "text": self.text })
    }
}

impl ViewState for TextState {
    state_boilerplate!(kinds::TEXT);

    fn apply_snapshot(&mut self, data: &Value) -> Result<(), VizError> {
        let d: TextData = de(data).map_err(|m| bad(kinds::TEXT, format!("snapshot: {m}")))?;
        self.text = d.text;
        Ok(())
    }

    fn apply_patch(&mut self, ops: &[Value]) -> Result<(), VizError> {
        patch_each(kinds::TEXT, ops, |op| {
            match de::<TextOp>(op)? {
                TextOp::Set { text } => self.text = text,
                TextOp::Append { text } => self.text.push_str(&text),
            }
            Ok(())
        })
    }

    fn approx_bytes(&self) -> usize {
        64 + self.text.capacity() + value_bytes(&self.props)
    }
}
