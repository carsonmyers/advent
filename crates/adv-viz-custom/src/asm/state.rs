//! [`AsmState`]: the `asm` view's state, applied from snapshots and ops, read by renderers.

use super::protocol::{AsmOp, AsmProps, AsmSnapshot, KIND, ProgramLine, arg_text, parse_int_arg, parse_text};
use adv_viz::primitives::value_bytes;
use adv_viz::{ViewState, VizError};
use serde::Deserialize;
use serde_json::{Value, json};

fn bad(message: impl Into<String>) -> VizError {
    VizError::BadData { kind: KIND.to_string(), message: message.into() }
}

/// One program line.
#[derive(Debug, Clone, PartialEq)]
pub struct AsmLine {
    op: String,
    args: Vec<String>,
    text: String,
    original: String,
    mark: Option<String>,
    edits: u32,
}

impl AsmLine {
    fn from_program(p: &ProgramLine) -> Self {
        match p {
            ProgramLine::Text(t) => {
                let (op, args) = parse_text(t);
                Self { op, args, text: t.clone(), original: t.clone(), mark: None, edits: 0 }
            }
            ProgramLine::Instr { op, args, original } => {
                let args: Vec<String> = args.iter().map(arg_text).collect();
                let text = join(op, &args);
                let original = original.clone().unwrap_or_else(|| text.clone());
                Self { op: op.clone(), args, text, original, mark: None, edits: 0 }
            }
        }
    }
    /// The op word (first word of the text).
    pub fn op(&self) -> &str {
        &self.op
    }
    pub fn args(&self) -> &[String] {
        &self.args
    }
    /// Current text.
    pub fn text(&self) -> &str {
        &self.text
    }
    /// Text as of the last snapshot (or the snapshot's `original`).
    pub fn original(&self) -> &str {
        &self.original
    }
    /// Whether the current text differs from the original (an edit back to the original text
    /// un-modifies the line).
    pub fn is_modified(&self) -> bool {
        self.text != self.original
    }
    /// Number of `edit` ops applied to this line since the snapshot.
    pub fn edits(&self) -> u32 {
        self.edits
    }
    /// Sticky style from a `mark` op.
    pub fn mark(&self) -> Option<&str> {
        self.mark.as_deref()
    }
}

fn join(op: &str, args: &[String]) -> String {
    if args.is_empty() { op.to_string() } else { format!("{op} {}", args.join(" ")) }
}

/// One register, in display order.
#[derive(Debug, Clone, PartialEq)]
pub struct Register {
    pub name: String,
    pub value: i64,
    /// Set by the last `step`'s `regs` or a later `set_reg`.
    pub changed: bool,
}

/// State of an `asm` view. See the crate `GUIDE.md` for the protocol.
#[derive(Debug, Clone)]
pub struct AsmState {
    props: AsmProps,
    jump_ops: Vec<String>,
    lines: Vec<AsmLine>,
    pc: i64,
    regs: Vec<Register>,
    counts: Vec<u64>,
    max_count: u64,
    output: Vec<Value>,
    steps: u64,
    halted: bool,
    halt_reason: Option<String>,
    last_edit: Option<usize>,
}

impl AsmState {
    /// A new, empty state. Fails on unparsable props or a radix other than 2, 8, 10, 16.
    pub fn new(props: &Value) -> Result<Self, VizError> {
        let props: AsmProps = if props.is_null() {
            AsmProps::default()
        } else {
            AsmProps::deserialize(props).map_err(|e| bad(format!("props: {e}")))?
        };
        if ![2, 8, 10, 16].contains(&props.radix) {
            return Err(bad(format!("props: radix must be 2, 8, 10 or 16 (got {})", props.radix)));
        }
        let jump_ops = props.jump_ops.iter().map(|s| s.to_ascii_lowercase()).collect();
        Ok(Self {
            props,
            jump_ops,
            lines: vec![],
            pc: 0,
            regs: vec![],
            counts: vec![],
            max_count: 0,
            output: vec![],
            steps: 0,
            halted: false,
            halt_reason: None,
            last_edit: None,
        })
    }

    // ------------------------------------------------------------------ accessors

    pub fn props(&self) -> &AsmProps {
        &self.props
    }
    pub fn lines(&self) -> &[AsmLine] {
        &self.lines
    }
    pub fn line(&self, i: usize) -> Option<&AsmLine> {
        self.lines.get(i)
    }
    pub fn len(&self) -> usize {
        self.lines.len()
    }
    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }
    /// The raw pc (may be outside the program).
    pub fn pc(&self) -> i64 {
        self.pc
    }
    /// The pc as a line index, when it is inside the program.
    pub fn pc_line(&self) -> Option<usize> {
        usize::try_from(self.pc).ok().filter(|&p| p < self.lines.len())
    }
    /// Registers in display order (`props.registers` first, then first-seen order).
    pub fn registers(&self) -> &[Register] {
        &self.regs
    }
    pub fn register(&self, name: &str) -> Option<i64> {
        self.regs.iter().find(|r| r.name == name).map(|r| r.value)
    }
    /// Per-line execution counts (same length as `lines()`).
    pub fn counts(&self) -> &[u64] {
        &self.counts
    }
    pub fn exec_count(&self, line: usize) -> u64 {
        self.counts.get(line).copied().unwrap_or(0)
    }
    pub fn max_count(&self) -> u64 {
        self.max_count
    }
    /// Heat of `line` in `0.0..=1.0`, log-scaled: `ln(1+count) / ln(1+max)`. 0 if never run.
    pub fn hotness(&self, line: usize) -> f32 {
        let c = self.exec_count(line);
        if c == 0 || self.max_count == 0 {
            return 0.0;
        }
        ((c as f64).ln_1p() / (self.max_count as f64).ln_1p()) as f32
    }
    pub fn output(&self) -> &[Value] {
        &self.output
    }
    /// Output values formatted with [`AsmState::format_json`], comma-separated.
    pub fn output_text(&self) -> String {
        self.output.iter().map(|v| self.format_json(v)).collect::<Vec<_>>().join(",")
    }
    /// Steps executed (`step` ops since the snapshot, plus the snapshot's `step`).
    pub fn steps(&self) -> u64 {
        self.steps
    }
    pub fn halted(&self) -> bool {
        self.halted
    }
    pub fn halt_reason(&self) -> Option<&str> {
        self.halt_reason.as_deref()
    }
    /// The line edited since the last `step`, if any (the "just modified" line).
    pub fn last_edit(&self) -> Option<usize> {
        self.last_edit
    }
    /// Number of lines currently differing from their original text.
    pub fn modified_count(&self) -> usize {
        self.lines.iter().filter(|l| l.is_modified()).count()
    }
    /// Whether `op` is in `props.jump_ops` (case-insensitive).
    pub fn is_jump_op(&self, op: &str) -> bool {
        self.jump_ops.iter().any(|j| j.eq_ignore_ascii_case(op))
    }
    /// The static jump target of `line`: its op is a jump op and its last argument is an
    /// integer. Signed operands (`+3`/`-2`) are relative; unsigned ones are relative too unless
    /// `props.absolute_jumps`. The target may lie outside the program.
    pub fn jump_target(&self, line: usize) -> Option<i64> {
        let l = self.lines.get(line)?;
        if !self.is_jump_op(&l.op) {
            return None;
        }
        let (v, signed) = parse_int_arg(l.args.last()?)?;
        if self.props.absolute_jumps && !signed { Some(v) } else { (line as i64).checked_add(v) }
    }
    /// Every line with a static jump target, as `(line, target)`.
    pub fn jump_targets(&self) -> Vec<(usize, i64)> {
        (0..self.lines.len()).filter_map(|i| self.jump_target(i).map(|t| (i, t))).collect()
    }
    /// Format an integer in `props.radix` (`-` for negatives, no prefix).
    pub fn format_value(&self, v: i64) -> String {
        let (neg, m) = (v < 0, v.unsigned_abs());
        let s = match self.props.radix {
            2 => format!("{m:b}"),
            8 => format!("{m:o}"),
            16 => format!("{m:x}"),
            _ => m.to_string(),
        };
        if neg { format!("-{s}") } else { s }
    }
    /// Format an output value: integers via [`AsmState::format_value`], strings as is.
    pub fn format_json(&self, v: &Value) -> String {
        match v {
            Value::Number(n) if n.as_i64().is_some() => self.format_value(n.as_i64().unwrap_or(0)),
            other => arg_text(other),
        }
    }

    /// Canonical deterministic dump (for tests and debugging).
    pub fn to_json(&self) -> Value {
        json!({
            "pc": self.pc,
            "steps": self.steps,
            "halted": self.halted,
            "lines": self.lines.iter().enumerate().map(|(i, l)| json!({
                "text": l.text, "original": l.original, "modified": l.is_modified(),
                "count": self.exec_count(i), "mark": l.mark,
            })).collect::<Vec<_>>(),
            "registers": self.regs.iter().map(|r| json!([r.name, r.value, r.changed])).collect::<Vec<_>>(),
            "output": self.output,
        })
    }

    // ------------------------------------------------------------------ mutation

    fn order_index(&self, name: &str) -> Option<usize> {
        self.props.registers.iter().position(|r| r == name)
    }

    /// Set (or insert in display order) a register.
    fn put_reg(&mut self, name: &str, value: i64, changed: bool) {
        if let Some(r) = self.regs.iter_mut().find(|r| r.name == name) {
            r.value = value;
            r.changed |= changed;
            return;
        }
        let reg = Register { name: name.to_string(), value, changed };
        let pos = match self.order_index(name) {
            Some(k) => self
                .regs
                .iter()
                .position(|r| self.order_index(&r.name).is_none_or(|j| j > k))
                .unwrap_or(self.regs.len()),
            None => self.regs.len(),
        };
        self.regs.insert(pos, reg);
    }

    fn line_mut(&mut self, line: usize) -> Result<&mut AsmLine, String> {
        let n = self.lines.len();
        self.lines.get_mut(line).ok_or_else(|| format!("line {line} out of range (program has {n} lines)"))
    }

    fn apply_op(&mut self, op: AsmOp) -> Result<(), String> {
        match op {
            AsmOp::Step { pc, regs, executed } => {
                let ex = executed.unwrap_or(self.pc);
                if let Ok(i) = usize::try_from(ex)
                    && let Some(c) = self.counts.get_mut(i)
                {
                    *c += 1;
                    self.max_count = self.max_count.max(*c);
                }
                for r in &mut self.regs {
                    r.changed = false;
                }
                for (name, v) in regs {
                    self.put_reg(&name, v, true);
                }
                self.pc = pc;
                self.steps += 1;
                self.last_edit = None;
            }
            AsmOp::SetReg { name, value } => {
                if name.is_empty() {
                    return Err("set_reg: empty register name".into());
                }
                self.put_reg(&name, value, true);
            }
            AsmOp::Edit { line, op, args, text } => {
                let l = self.line_mut(line)?;
                match (text, op, args) {
                    (Some(t), None, None) => {
                        let (o, a) = parse_text(&t);
                        l.op = o;
                        l.args = a;
                        l.text = t;
                    }
                    (Some(_), _, _) => return Err("edit: give either `text` or `op`/`args`, not both".into()),
                    (None, None, None) => return Err("edit: needs `text`, `op` or `args`".into()),
                    (None, op, args) => {
                        if let Some(o) = &op
                            && o.trim().is_empty()
                        {
                            return Err("edit: empty `op`".into());
                        }
                        match (op, args) {
                            (Some(o), None) => {
                                // Keep the line's formatting: replace only the first word.
                                let rest = l.text.trim_start().find(char::is_whitespace).map(|i| {
                                    let t = l.text.trim_start();
                                    t[i..].to_string()
                                });
                                l.text = format!("{o}{}", rest.unwrap_or_default());
                                l.op = o;
                            }
                            (o, Some(a)) => {
                                if let Some(o) = o {
                                    l.op = o;
                                }
                                l.args = a.iter().map(arg_text).collect();
                                l.text = join(&l.op, &l.args);
                            }
                            (None, None) => unreachable!(),
                        }
                    }
                }
                l.edits += 1;
                self.last_edit = Some(line);
            }
            AsmOp::Out { value } => self.output.push(value),
            AsmOp::Halt { reason } => {
                self.halted = true;
                self.halt_reason = reason;
            }
            AsmOp::Mark { line, style } => {
                self.line_mut(line)?.mark = style;
            }
        }
        Ok(())
    }
}

impl ViewState for AsmState {
    fn kind(&self) -> &str {
        KIND
    }

    /// Replace the program and machine state. Props are kept; marks, change flags and the
    /// heatmap (unless `counts` is given) are reset. A bad snapshot changes nothing.
    fn apply_snapshot(&mut self, data: &Value) -> Result<(), VizError> {
        let snap = AsmSnapshot::deserialize(data).map_err(|e| bad(format!("snapshot: {e}")))?;
        let lines: Vec<AsmLine> = snap.program.iter().map(AsmLine::from_program).collect();
        let mut counts = snap.counts.unwrap_or_default();
        counts.resize(lines.len(), 0);
        self.max_count = counts.iter().copied().max().unwrap_or(0);
        self.counts = counts;
        self.lines = lines;
        self.pc = snap.pc;
        self.regs.clear();
        for (name, v) in &snap.registers {
            self.put_reg(name, *v, false);
        }
        self.output = snap.output;
        self.steps = snap.step.unwrap_or(0);
        self.halted = snap.halted;
        self.halt_reason = None;
        self.last_edit = None;
        Ok(())
    }

    /// Apply each op independently; a bad op leaves the state unchanged for that op, later ops
    /// still apply, and the first error is returned as `op #i: …`.
    fn apply_patch(&mut self, ops: &[Value]) -> Result<(), VizError> {
        let mut first: Option<VizError> = None;
        for (i, raw) in ops.iter().enumerate() {
            let res = AsmOp::deserialize(raw).map_err(|e| e.to_string()).and_then(|op| self.apply_op(op));
            if let Err(m) = res
                && first.is_none()
            {
                first = Some(bad(format!("op #{i}: {m}")));
            }
        }
        first.map_or(Ok(()), Err)
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }

    fn approx_bytes(&self) -> usize {
        std::mem::size_of::<Self>()
            + self
                .lines
                .iter()
                .map(|l| {
                    96 + l.op.len()
                        + l.text.len()
                        + l.original.len()
                        + l.args.iter().map(|a| a.len() + 24).sum::<usize>()
                })
                .sum::<usize>()
            + self.regs.iter().map(|r| r.name.len() + 48).sum::<usize>()
            + self.counts.len() * 8
            + self.output.iter().map(value_bytes).sum::<usize>()
    }
}
