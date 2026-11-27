use super::common::*;
use crate::{ViewState, VizError};
use adv_protocol::views::{MemoryData, MemoryOp, MemoryProps, kinds};
use indexmap::IndexMap;
use serde_json::{Value, json};

/// Largest number of cells a `memory` view grows to through `set`.
pub const MAX_MEMORY_CELLS: usize = 1 << 24;

/// State of a `memory` view: a contiguous block of `i64` cells starting at address `base`.
///
/// `set` beyond the end grows the block with zeros (up to [`MAX_MEMORY_CELLS`]); `set` below
/// `base` is an error. Pointers (`ip`, `sp`, ...) and highlights are by address and may lie
/// outside the block. A snapshot clears pointers and highlights.
#[derive(Debug, Clone, Default)]
pub struct MemoryState {
    props: MemoryProps,
    base: i64,
    cells: Vec<i64>,
    pointers: IndexMap<String, i64>,
    highlights: Highlights<i64>,
}

impl MemoryState {
    pub fn new(props: MemoryProps) -> Result<Self, String> {
        if let Some(r) = props.radix
            && ![2, 8, 10, 16].contains(&r)
        {
            return Err(format!("props: unsupported radix {r}"));
        }
        if props.width == Some(0) {
            return Err("props: width must be > 0".into());
        }
        Ok(Self { props, ..Default::default() })
    }
    pub fn props(&self) -> &MemoryProps {
        &self.props
    }
    /// Display radix (2, 8, 10 or 16; default 10).
    pub fn radix(&self) -> u32 {
        self.props.radix.unwrap_or(10)
    }
    /// Cells per display row (default 16).
    pub fn row_width(&self) -> usize {
        self.props.width.unwrap_or(16)
    }
    pub fn base(&self) -> i64 {
        self.base
    }
    /// One past the last address.
    pub fn end(&self) -> i64 {
        self.base + self.cells.len() as i64
    }
    pub fn cells(&self) -> &[i64] {
        &self.cells
    }
    pub fn len(&self) -> usize {
        self.cells.len()
    }
    pub fn is_empty(&self) -> bool {
        self.cells.is_empty()
    }
    pub fn get(&self, addr: i64) -> Option<i64> {
        let off = addr.checked_sub(self.base)?;
        if off < 0 {
            return None;
        }
        self.cells.get(off as usize).copied()
    }
    pub fn pointers(&self) -> impl Iterator<Item = (&str, i64)> {
        self.pointers.iter().map(|(k, &v)| (k.as_str(), v))
    }
    pub fn pointer(&self, name: &str) -> Option<i64> {
        self.pointers.get(name).copied()
    }
    pub fn pointers_at(&self, addr: i64) -> Vec<&str> {
        self.pointers.iter().filter(|(_, v)| **v == addr).map(|(k, _)| k.as_str()).collect()
    }
    pub fn highlight_of(&self, addr: i64) -> Option<&str> {
        self.highlights.style_of(&addr)
    }
    pub fn highlights(&self) -> &Highlights<i64> {
        &self.highlights
    }
    /// Format a value in the display radix (negative values get a leading `-`).
    pub fn format_value(&self, v: i64) -> String {
        let r = self.radix();
        if r == 10 {
            return v.to_string();
        }
        let neg = v < 0;
        let mut u = v.unsigned_abs();
        if u == 0 {
            return "0".into();
        }
        let mut digits = Vec::new();
        while u > 0 {
            digits.push(std::char::from_digit((u % r as u64) as u32, r).unwrap());
            u /= r as u64;
        }
        if neg {
            digits.push('-');
        }
        digits.iter().rev().collect()
    }
    pub fn to_json(&self) -> Value {
        json!({ "base": self.base, "cells": self.cells, "pointers": self.pointers, "highlights": self.highlights.to_json() })
    }

    fn apply_op(&mut self, op: MemoryOp) -> Result<(), String> {
        match op {
            MemoryOp::Set { addr, v } => {
                let off = addr
                    .checked_sub(self.base)
                    .filter(|o| *o >= 0)
                    .ok_or_else(|| format!("set: address {addr} below base {}", self.base))?
                    as u64;
                if off >= MAX_MEMORY_CELLS as u64 {
                    return Err(format!("set: address {addr} beyond the {MAX_MEMORY_CELLS}-cell limit"));
                }
                let off = off as usize;
                if off >= self.cells.len() {
                    self.cells.resize(off + 1, 0);
                }
                self.cells[off] = v;
            }
            MemoryOp::Pointer { name, addr: Some(a) } => {
                self.pointers.insert(name, a);
            }
            MemoryOp::Pointer { name, addr: None } => {
                self.pointers.shift_remove(&name);
            }
            MemoryOp::Highlight { addrs, style } => self.highlights.add(&style, addrs),
            MemoryOp::ClearHighlight { style } => self.highlights.clear(style.as_deref()),
        }
        Ok(())
    }
}

impl ViewState for MemoryState {
    state_boilerplate!(kinds::MEMORY);

    fn apply_snapshot(&mut self, data: &Value) -> Result<(), VizError> {
        let d: MemoryData = de(data).map_err(|m| bad(kinds::MEMORY, format!("snapshot: {m}")))?;
        self.base = d.base;
        self.cells = d.cells;
        self.pointers.clear();
        self.highlights.clear(None);
        Ok(())
    }

    fn apply_patch(&mut self, ops: &[Value]) -> Result<(), VizError> {
        patch_each(kinds::MEMORY, ops, |op| self.apply_op(de::<MemoryOp>(op)?))
    }

    fn approx_bytes(&self) -> usize {
        64 + self.cells.capacity() * 8
            + self.pointers.keys().map(|k| 48 + k.len()).sum::<usize>()
            + self.highlights.approx_bytes(8)
    }
}
