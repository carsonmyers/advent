use super::common::*;
use crate::{VizError, ViewState};
use adv_protocol::views::{CodeData, CodeOp, kinds};
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// State of a `code` view: a program listing with a program counter, per-line annotations and
/// sticky per-line highlights.
///
/// `insert_line`/`delete_line` shift annotations and highlights so they stay attached to their
/// lines (a deleted line's annotation/highlights are dropped); `pc` is **not** shifted (the
/// solution sets it explicitly) and may point past the end (e.g. a halted program).
/// `edit_line`/`delete_line`/`annotate` on a missing line are errors. A snapshot clears
/// annotations and highlights.
#[derive(Debug, Clone, Default)]
pub struct CodeState {
    props: Value,
    lines: Vec<String>,
    pc: Option<usize>,
    annotations: BTreeMap<usize, String>,
    highlights: Highlights<usize>,
}

impl CodeState {
    pub fn new(props: Value) -> Self {
        Self { props, ..Default::default() }
    }
    pub fn props(&self) -> &Value {
        &self.props
    }
    pub fn lines(&self) -> &[String] {
        &self.lines
    }
    pub fn line(&self, i: usize) -> Option<&str> {
        self.lines.get(i).map(|s| s.as_str())
    }
    pub fn len(&self) -> usize {
        self.lines.len()
    }
    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }
    pub fn pc(&self) -> Option<usize> {
        self.pc
    }
    pub fn annotation(&self, line: usize) -> Option<&str> {
        self.annotations.get(&line).map(|s| s.as_str())
    }
    /// Annotations by ascending line.
    pub fn annotations(&self) -> impl Iterator<Item = (usize, &str)> {
        self.annotations.iter().map(|(&l, s)| (l, s.as_str()))
    }
    pub fn highlight_of(&self, line: usize) -> Option<&str> {
        self.highlights.style_of(&line)
    }
    pub fn highlights(&self) -> &Highlights<usize> {
        &self.highlights
    }
    pub fn to_json(&self) -> Value {
        json!({
            "lines": self.lines,
            "pc": self.pc,
            "annotations": self.annotations.iter().map(|(l, s)| json!([l, s])).collect::<Vec<_>>(),
            "highlights": self.highlights.to_json(),
        })
    }

    fn check(&self, what: &str, line: usize) -> Result<(), String> {
        if line >= self.lines.len() {
            Err(format!("{what}: line {line} out of bounds (len {})", self.lines.len()))
        } else {
            Ok(())
        }
    }

    fn apply_op(&mut self, op: CodeOp) -> Result<(), String> {
        match op {
            CodeOp::Pc { line } => self.pc = line,
            CodeOp::EditLine { line, text } => {
                self.check("edit_line", line)?;
                self.lines[line] = text;
            }
            CodeOp::InsertLine { line, text } => {
                if line > self.lines.len() {
                    return Err(format!("insert_line: line {line} out of bounds (len {})", self.lines.len()));
                }
                self.lines.insert(line, text);
                let shift = |l: &usize| Some(if *l >= line { l + 1 } else { *l });
                self.annotations = std::mem::take(&mut self.annotations)
                    .into_iter()
                    .map(|(l, s)| (shift(&l).unwrap(), s))
                    .collect();
                self.highlights.remap(shift);
            }
            CodeOp::DeleteLine { line } => {
                self.check("delete_line", line)?;
                self.lines.remove(line);
                let shift = |l: &usize| match (*l).cmp(&line) {
                    std::cmp::Ordering::Less => Some(*l),
                    std::cmp::Ordering::Equal => None,
                    std::cmp::Ordering::Greater => Some(l - 1),
                };
                self.annotations = std::mem::take(&mut self.annotations)
                    .into_iter()
                    .filter_map(|(l, s)| shift(&l).map(|l| (l, s)))
                    .collect();
                self.highlights.remap(shift);
            }
            CodeOp::Annotate { line, text } => {
                self.check("annotate", line)?;
                if text.is_empty() {
                    self.annotations.remove(&line);
                } else {
                    self.annotations.insert(line, text);
                }
            }
            CodeOp::Highlight { lines, style } => self.highlights.add(&style, lines),
            CodeOp::ClearHighlight { style } => self.highlights.clear(style.as_deref()),
        }
        Ok(())
    }
}

impl ViewState for CodeState {
    state_boilerplate!(kinds::CODE);

    fn apply_snapshot(&mut self, data: &Value) -> Result<(), VizError> {
        let d: CodeData = de(data).map_err(|m| bad(kinds::CODE, format!("snapshot: {m}")))?;
        self.lines = d.lines;
        self.pc = d.pc;
        self.annotations.clear();
        self.highlights.clear(None);
        Ok(())
    }

    fn apply_patch(&mut self, ops: &[Value]) -> Result<(), VizError> {
        patch_each(kinds::CODE, ops, |op| self.apply_op(de::<CodeOp>(op)?))
    }

    fn approx_bytes(&self) -> usize {
        64 + self.lines.iter().map(|l| 24 + l.len()).sum::<usize>()
            + self.annotations.values().map(|a| 48 + a.len()).sum::<usize>()
            + self.highlights.approx_bytes(8)
    }
}
