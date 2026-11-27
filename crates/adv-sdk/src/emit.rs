//! The output side of the SDK: one shared, cheaply cloneable [`Emitter`].
//!
//! [`crate::Ctx`], every view handle and every kit structure that was `show`n hold a clone of the
//! same emitter (`Rc<RefCell<..>>`), so instrumented code never fights the borrow checker over
//! `&mut ctx`.
//!
//! Output rules:
//! * stdout goes through one 64 KiB `BufWriter`, flushed at exit and at most every 50 ms when a
//!   message completes (so a live UI sees progress), never per line.
//! * Consecutive patch ops for the same view are **coalesced** into one `patch` line (up to 1024
//!   ops); any other message closes the open line first, so ordering is preserved exactly.
//! * Gating: logs/progress/values at verbosity ≥ 1; views, snapshots, frames and layout at ≥ 2
//!   (ndjson only); patches at ≥ 3. At 2, changed views are re-sent as snapshots at `frame()`.
//! * Views are declared lazily: the `view` + initial `snapshot` lines are written right before the
//!   next output, so builder calls like `.title(..)` after creation cost nothing extra.
//! * I/O errors (e.g. the companion closed the pipe) are swallowed; output stops.

use crate::shadow::{Change, Op, Shadow};
use adv_protocol::{Format, LayoutNode, LogLevel, Message, encode};
use serde_json::Value;
use std::cell::RefCell;
use std::collections::HashMap;
use std::fmt::Display;
use std::io::{BufWriter, Write};
use std::rc::Rc;
use std::time::{Duration, Instant};

const FLUSH_INTERVAL: Duration = Duration::from_millis(50);
const PROGRESS_INTERVAL: Duration = Duration::from_millis(20);
const MAX_OPS_PER_LINE: usize = 1024;

/// Shared output handle. Cloning is cheap (an `Rc` bump).
#[derive(Clone)]
pub struct Emitter(Rc<RefCell<Inner>>);

pub(crate) struct Slot {
    pub id: String,
    id_json: String,
    pub kind: String,
    pub title: Option<String>,
    pub props: Value,
    pub shadow: Shadow,
    declared: bool,
    data_dirty: bool,
    deco_dirty: bool,
}

pub(crate) struct Inner {
    verbosity: u8,
    ndjson: bool,
    out: BufWriter<Box<dyn Write>>,
    err: Box<dyn Write>,
    slots: Vec<Slot>,
    by_id: HashMap<String, usize>,
    pending_decl: bool,
    open_patch: Option<usize>,
    open_ops: usize,
    last_flush: Instant,
    last_progress: Option<Instant>,
    broken: bool,
}

impl Emitter {
    /// Create an emitter. `out` receives protocol lines (or, in plain mode, just the answer);
    /// `err` receives plain-mode logs and error text.
    pub fn new(verbosity: u8, format: Format, out: Box<dyn Write>, err: Box<dyn Write>) -> Self {
        Emitter(Rc::new(RefCell::new(Inner {
            verbosity,
            ndjson: format == Format::Ndjson,
            out: BufWriter::with_capacity(1 << 16, out),
            err,
            slots: vec![],
            by_id: HashMap::new(),
            pending_decl: false,
            open_patch: None,
            open_ops: 0,
            last_flush: Instant::now(),
            last_progress: None,
            broken: false,
        })))
    }

    pub fn verbosity(&self) -> u8 {
        self.0.borrow().verbosity
    }
    pub fn is_ndjson(&self) -> bool {
        self.0.borrow().ndjson
    }
    /// Views/snapshots/frames are emitted (ndjson and verbosity ≥ 2).
    pub fn views_enabled(&self) -> bool {
        self.0.borrow().views_on()
    }
    /// Every patch is emitted (ndjson and verbosity ≥ 3).
    pub fn patches_enabled(&self) -> bool {
        self.0.borrow().patches_on()
    }

    /// Write a raw protocol message (ndjson mode only, no verbosity gating).
    pub fn send(&self, msg: &Message) {
        let mut i = self.0.borrow_mut();
        if i.ndjson {
            i.write_msg(msg);
        }
    }

    /// Flush everything buffered (closing any open patch line).
    pub fn flush(&self) {
        let mut i = self.0.borrow_mut();
        i.close_patch();
        i.flush_now();
    }

    pub(crate) fn hello(&self) {
        self.send(&Message::hello(concat!("rust/", env!("CARGO_PKG_VERSION"))));
    }

    pub(crate) fn log(&self, level: LogLevel, msg: &dyn Display) {
        let mut i = self.0.borrow_mut();
        if i.verbosity < 1 {
            return;
        }
        if i.ndjson {
            i.write_msg(&Message::Log { level, msg: msg.to_string() });
        } else {
            let prefix = match level {
                LogLevel::Info => "",
                LogLevel::Trace => "[trace] ",
                LogLevel::Debug => "[debug] ",
                LogLevel::Warn => "[warn] ",
                LogLevel::Error => "[error] ",
            };
            let _ = writeln!(i.err, "{prefix}{msg}");
        }
    }

    pub(crate) fn progress(&self, done: u64, total: Option<u64>, label: Option<&str>) {
        let mut i = self.0.borrow_mut();
        if i.verbosity < 1 || !i.ndjson {
            return;
        }
        let now = Instant::now();
        let last = total.is_some_and(|t| done >= t);
        if !last && i.last_progress.is_some_and(|p| now.duration_since(p) < PROGRESS_INTERVAL) {
            return;
        }
        i.last_progress = Some(now);
        i.write_msg(&Message::Progress { done, total, label: label.map(Into::into) });
    }

    pub(crate) fn value(&self, name: &str, value: Value) {
        let mut i = self.0.borrow_mut();
        if i.verbosity >= 1 && i.ndjson {
            i.write_msg(&Message::Value { name: name.into(), value });
        }
    }

    pub(crate) fn frame(&self, label: Option<&str>) {
        let mut i = self.0.borrow_mut();
        if !i.views_on() {
            return;
        }
        i.sync_dirty();
        i.write_msg(&Message::Frame { label: label.map(Into::into) });
    }

    pub(crate) fn layout(&self, root: LayoutNode) {
        let mut i = self.0.borrow_mut();
        if i.views_on() {
            i.write_msg(&Message::Layout { root });
        }
    }

    /// Declare (or re-declare) a view. Returns `None` when views are disabled.
    pub(crate) fn declare(&self, id: &str, kind: &str, shadow: Shadow) -> Option<usize> {
        let mut i = self.0.borrow_mut();
        if !i.views_on() {
            return None;
        }
        let slot = Slot {
            id: id.to_string(),
            id_json: serde_json::to_string(id).unwrap(),
            kind: kind.to_string(),
            title: None,
            props: Value::Null,
            shadow,
            declared: false,
            data_dirty: false,
            deco_dirty: false,
        };
        let idx = match i.by_id.get(id) {
            Some(&idx) => {
                if i.open_patch == Some(idx) {
                    i.close_patch();
                }
                i.slots[idx] = slot;
                idx
            }
            None => {
                i.slots.push(slot);
                let idx = i.slots.len() - 1;
                i.by_id.insert(id.to_string(), idx);
                idx
            }
        };
        i.pending_decl = true;
        Some(idx)
    }

    /// Change title/props; the view is re-declared (with a fresh snapshot) before the next output.
    pub(crate) fn set_meta(&self, slot: usize, f: impl FnOnce(&mut Option<String>, &mut Value)) {
        let mut i = self.0.borrow_mut();
        if i.open_patch == Some(slot) {
            i.close_patch();
        }
        let s = &mut i.slots[slot];
        f(&mut s.title, &mut s.props);
        s.declared = false;
        i.pending_decl = true;
    }

    /// Apply a patch op: mirror it, then emit it (v3) or mark the view dirty (v2).
    pub(crate) fn op(&self, slot: usize, op: Op) {
        let mut i = self.0.borrow_mut();
        if i.pending_decl {
            i.close_patch();
            i.declare_pending();
        }
        if i.patches_on() {
            i.write_op(slot, &op);
            if !matches!(op, Op::Raw(_)) {
                i.slots[slot].shadow.apply(op);
            }
        } else {
            let s = &mut i.slots[slot];
            match s.shadow.apply(op) {
                Change::Data => s.data_dirty = true,
                Change::Deco => s.deco_dirty = true,
            }
        }
    }

    /// Replace the view's whole state (an explicit snapshot).
    pub(crate) fn replace(&self, slot: usize, shadow: Shadow) {
        let mut i = self.0.borrow_mut();
        if i.open_patch == Some(slot) {
            i.close_patch();
        }
        let s = &mut i.slots[slot];
        s.shadow = shadow;
        if !s.declared {
            return; // the pending declaration carries the new snapshot
        }
        if i.patches_on() {
            i.close_patch();
            i.write_snapshot(slot);
        } else {
            i.slots[slot].data_dirty = true;
        }
    }

    pub(crate) fn lookup(&self, id: &str) -> Option<(usize, String)> {
        let i = self.0.borrow();
        i.by_id.get(id).map(|&s| (s, i.slots[s].kind.clone()))
    }

    pub(crate) fn slot_id(&self, slot: usize) -> String {
        self.0.borrow().slots[slot].id.clone()
    }

    /// End of a run: declare pending views and send snapshots of views changed since the last
    /// frame (no frame message), so the final state is visible.
    pub(crate) fn finish(&self) {
        let mut i = self.0.borrow_mut();
        if i.views_on() {
            i.sync_dirty();
        }
        i.close_patch();
    }

    pub(crate) fn answer(&self, value: &str) {
        let mut i = self.0.borrow_mut();
        if i.ndjson {
            i.write_msg(&Message::Answer { value: value.to_string() });
        } else {
            i.close_patch();
            let _ = writeln!(i.out, "{value}");
        }
        i.flush_now();
    }

    pub(crate) fn error(&self, msg: &str) {
        let mut i = self.0.borrow_mut();
        if i.ndjson {
            i.write_msg(&Message::Error { msg: msg.to_string() });
        }
        i.flush_now();
        let _ = writeln!(i.err, "error: {msg}");
        let _ = i.err.flush();
    }
}

impl Inner {
    fn views_on(&self) -> bool {
        self.ndjson && self.verbosity >= 2
    }
    fn patches_on(&self) -> bool {
        self.ndjson && self.verbosity >= 3
    }

    fn io(&mut self, r: std::io::Result<()>) {
        if r.is_err() {
            self.broken = true;
        }
    }

    fn flush_now(&mut self) {
        let r = self.out.flush();
        self.io(r);
        self.last_flush = Instant::now();
    }

    fn maybe_flush(&mut self) {
        if self.last_flush.elapsed() >= FLUSH_INTERVAL {
            self.flush_now();
        }
    }

    fn close_patch(&mut self) {
        if self.open_patch.take().is_some() {
            let r = self.out.write_all(b"]}\n");
            self.io(r);
        }
    }

    /// Prepare for a complete message line.
    fn begin(&mut self) {
        self.close_patch();
        if self.pending_decl {
            self.declare_pending();
        }
    }

    fn write_msg(&mut self, msg: &Message) {
        if self.broken {
            return;
        }
        self.begin();
        let line = encode(msg);
        let r = self.out.write_all(line.as_bytes()).and_then(|_| self.out.write_all(b"\n"));
        self.io(r);
        self.maybe_flush();
    }

    fn declare_pending(&mut self) {
        self.pending_decl = false;
        for idx in 0..self.slots.len() {
            if self.slots[idx].declared {
                continue;
            }
            let s = &mut self.slots[idx];
            s.declared = true;
            s.data_dirty = false;
            s.deco_dirty = false;
            let msg = Message::View {
                id: s.id.clone(),
                kind: s.kind.clone(),
                title: s.title.clone(),
                props: s.props.clone(),
            };
            let line = encode(&msg);
            let r = self.out.write_all(line.as_bytes()).and_then(|_| self.out.write_all(b"\n"));
            self.io(r);
            if self.slots[idx].shadow.has_snapshot() {
                self.write_snapshot(idx);
            }
        }
    }

    /// Write `snapshot` for a slot, followed by a decorations patch if there are any.
    fn write_snapshot(&mut self, idx: usize) {
        let s = &self.slots[idx];
        let mut buf: Vec<u8> = Vec::with_capacity(256);
        buf.extend_from_slice(br#"{"$adv":"snapshot","id":"#);
        buf.extend_from_slice(s.id_json.as_bytes());
        buf.extend_from_slice(br#","data":"#);
        let _ = s.shadow.write_snapshot(&mut buf);
        buf.extend_from_slice(b"}\n");
        let deco = s.shadow.decorations(true);
        let r = self.out.write_all(&buf);
        self.io(r);
        self.write_patch_line(idx, &deco);
    }

    fn write_patch_line(&mut self, idx: usize, ops: &[Op]) {
        if ops.is_empty() {
            return;
        }
        let mut buf: Vec<u8> = Vec::with_capacity(128);
        buf.extend_from_slice(br#"{"$adv":"patch","id":"#);
        buf.extend_from_slice(self.slots[idx].id_json.as_bytes());
        buf.extend_from_slice(br#","ops":["#);
        for (n, op) in ops.iter().enumerate() {
            if n > 0 {
                buf.push(b',');
            }
            let _ = op.write(&mut buf);
        }
        buf.extend_from_slice(b"]}\n");
        let r = self.out.write_all(&buf);
        self.io(r);
    }

    fn write_op(&mut self, idx: usize, op: &Op) {
        if self.broken {
            return;
        }
        if self.open_patch != Some(idx) || self.open_ops >= MAX_OPS_PER_LINE {
            self.begin();
            let r = self
                .out
                .write_all(br#"{"$adv":"patch","id":"#)
                .and_then(|_| self.out.write_all(self.slots[idx].id_json.as_bytes()))
                .and_then(|_| self.out.write_all(br#","ops":["#));
            self.io(r);
            self.open_patch = Some(idx);
            self.open_ops = 0;
        } else {
            let r = self.out.write_all(b",");
            self.io(r);
        }
        if op.write(&mut self.out).is_err() {
            self.broken = true;
        }
        self.open_ops += 1;
        if self.open_ops >= MAX_OPS_PER_LINE {
            self.close_patch();
            self.maybe_flush();
        }
    }

    /// v2: turn dirty mirrors into snapshots / decoration patches.
    fn sync_dirty(&mut self) {
        self.begin();
        for idx in 0..self.slots.len() {
            let s = &mut self.slots[idx];
            if !s.declared || !(s.data_dirty || s.deco_dirty) {
                continue;
            }
            let (data, deco) = (s.data_dirty, s.deco_dirty);
            s.data_dirty = false;
            s.deco_dirty = false;
            if let Shadow::Custom(c) = &mut s.shadow {
                let pending: Vec<Op> = std::mem::take(&mut c.pending).into_iter().map(Op::Raw).collect();
                if c.has_data && data {
                    self.write_snapshot(idx);
                }
                self.write_patch_line(idx, &pending);
                continue;
            }
            if data {
                self.write_snapshot(idx);
            } else if deco {
                let ops = s.shadow.decorations(false);
                self.write_patch_line(idx, &ops);
            }
        }
    }
}

impl Drop for Inner {
    fn drop(&mut self) {
        self.close_patch();
        let _ = self.out.flush();
    }
}
