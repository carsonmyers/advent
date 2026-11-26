use super::common::*;
use crate::{VizError, ViewState};
use adv_protocol::views::{GridData, GridOp, GridProps, kinds};
use indexmap::IndexMap;
use serde_json::{Value, json};

/// Largest grid accepted (cells), to keep a bad `resize`/snapshot from exhausting memory.
pub const MAX_GRID_CELLS: usize = 1 << 26;

/// The symbol id of the blank cell `" "` (always present).
pub const BLANK: u32 = 0;

const NO_ID: u32 = u32::MAX;

/// A text label drawn at a grid cell.
#[derive(Debug, Clone, PartialEq)]
pub struct GridMarker {
    pub x: i64,
    pub y: i64,
    pub label: String,
    pub style: Option<String>,
}

/// State of a `grid` view.
///
/// **Representation.** Cells are a row-major `Vec<u32>` of *symbol ids* (4 bytes per cell, no
/// per-cell heap allocation). Each distinct cell string is interned once in a symbol table:
/// [`GridState::symbol`] maps id → `&str`. Single ASCII characters resolve through a 128-entry
/// lookup table (no hashing); other strings go through an Fx-hashed map. Id [`BLANK`] (`0`) is
/// always `" "`, used for padding and as the default `resize` fill. The table is rebuilt on
/// snapshot and compacted when it grows much larger than the grid.
///
/// Renderers that colour by value can precompute a style per *symbol id* (see
/// [`GridState::symbols`] / [`GridState::palette_style`]) and then index by id per cell.
///
/// Highlights are sticky per style ([`Highlights`] keyed by `(x, y)`); markers are keyed by cell
/// (a new marker on the same cell replaces the old one) and kept in insertion order.
/// Highlights/markers outside the grid are kept (they may come into range after a resize) but
/// renderers should ignore them. A snapshot clears highlights and markers.
#[derive(Debug, Clone)]
pub struct GridState {
    props: GridProps,
    width: usize,
    height: usize,
    cells: Vec<u32>,
    symbols: Vec<String>,
    symbol_ids: FxHashMap<String, u32>,
    ascii: [u32; 128],
    highlights: Highlights<(i64, i64)>,
    markers: IndexMap<(i64, i64), GridMarker>,
}

impl GridState {
    pub fn new(props: GridProps) -> Self {
        let mut g = Self {
            props,
            width: 0,
            height: 0,
            cells: Vec::new(),
            symbols: Vec::new(),
            symbol_ids: FxHashMap::default(),
            ascii: [NO_ID; 128],
            highlights: Highlights::new(),
            markers: IndexMap::new(),
        };
        g.reset_symbols();
        g
    }

    fn reset_symbols(&mut self) {
        self.symbols.clear();
        self.symbol_ids.clear();
        self.ascii = [NO_ID; 128];
        let id = self.intern(" ");
        debug_assert_eq!(id, BLANK);
    }

    #[inline]
    fn intern(&mut self, s: &str) -> u32 {
        let b = s.as_bytes();
        if b.len() == 1 && b[0] < 128 {
            let slot = self.ascii[b[0] as usize];
            if slot != NO_ID {
                return slot;
            }
            let id = self.symbols.len() as u32;
            self.symbols.push(s.to_string());
            self.ascii[b[0] as usize] = id;
            return id;
        }
        if let Some(&id) = self.symbol_ids.get(s) {
            return id;
        }
        let id = self.symbols.len() as u32;
        self.symbols.push(s.to_string());
        self.symbol_ids.insert(s.to_string(), id);
        id
    }

    /// Drop symbols no longer referenced by any cell, if the table has grown large.
    fn maybe_compact(&mut self) {
        if self.symbols.len() <= 2 * self.cells.len() + 1024 {
            return;
        }
        let mut remap = vec![NO_ID; self.symbols.len()];
        let old = std::mem::take(&mut self.symbols);
        self.reset_symbols();
        remap[0] = BLANK;
        for c in &mut self.cells {
            let i = *c as usize;
            if remap[i] == NO_ID {
                let s = &old[i];
                let b = s.as_bytes();
                let id = self.symbols.len() as u32;
                self.symbols.push(s.clone());
                if b.len() == 1 && b[0] < 128 {
                    self.ascii[b[0] as usize] = id;
                } else {
                    self.symbol_ids.insert(s.clone(), id);
                }
                remap[i] = id;
            }
            *c = remap[i];
        }
    }

    #[inline]
    fn index(&self, x: i64, y: i64) -> Option<usize> {
        if x < 0 || y < 0 || x as u64 >= self.width as u64 || y as u64 >= self.height as u64 {
            None
        } else {
            Some(y as usize * self.width + x as usize)
        }
    }

    pub fn width(&self) -> usize {
        self.width
    }
    pub fn height(&self) -> usize {
        self.height
    }
    pub fn props(&self) -> &GridProps {
        &self.props
    }
    /// `props.cell_width`, default 1.
    pub fn cell_width(&self) -> u8 {
        self.props.cell_width.unwrap_or(1).max(1)
    }
    pub fn in_bounds(&self, x: i64, y: i64) -> bool {
        self.index(x, y).is_some()
    }
    /// Cell text; `""` when out of bounds.
    #[inline]
    pub fn get(&self, x: i64, y: i64) -> &str {
        self.try_get(x, y).unwrap_or("")
    }
    #[inline]
    pub fn try_get(&self, x: i64, y: i64) -> Option<&str> {
        self.index(x, y).map(|i| self.symbols[self.cells[i] as usize].as_str())
    }
    /// The cell as a `char` if it is exactly one character.
    pub fn get_char(&self, x: i64, y: i64) -> Option<char> {
        let s = self.try_get(x, y)?;
        let mut it = s.chars();
        let c = it.next()?;
        it.next().is_none().then_some(c)
    }
    /// Symbol id of a cell.
    #[inline]
    pub fn cell_id(&self, x: i64, y: i64) -> Option<u32> {
        self.index(x, y).map(|i| self.cells[i])
    }
    /// Text of a symbol id (`""` for an unknown id).
    #[inline]
    pub fn symbol(&self, id: u32) -> &str {
        self.symbols.get(id as usize).map_or("", |s| s.as_str())
    }
    /// The symbol table; index = id. May contain symbols no longer on the grid.
    pub fn symbols(&self) -> &[String] {
        &self.symbols
    }
    /// All cell ids, row-major (`width * height`).
    pub fn cell_ids(&self) -> &[u32] {
        &self.cells
    }
    /// Cell ids of row `y` (empty when out of range).
    pub fn row_ids(&self, y: usize) -> &[u32] {
        if y >= self.height {
            &[]
        } else {
            &self.cells[y * self.width..(y + 1) * self.width]
        }
    }
    /// Row `y` as a string (cells concatenated).
    pub fn row_string(&self, y: usize) -> String {
        self.row_ids(y).iter().map(|&id| self.symbol(id)).collect()
    }
    /// All rows as strings (compact CLI render).
    pub fn to_rows(&self) -> Vec<String> {
        (0..self.height).map(|y| self.row_string(y)).collect()
    }
    /// Palette style for a cell value (`props.palette`).
    pub fn palette_style(&self, value: &str) -> Option<&str> {
        self.props.palette.get(value).map(|s| s.as_str())
    }
    /// Palette style for a symbol id.
    pub fn symbol_style(&self, id: u32) -> Option<&str> {
        self.palette_style(self.symbol(id))
    }
    /// Most recently applied highlight style of a cell.
    #[inline]
    pub fn highlight_of(&self, x: i64, y: i64) -> Option<&str> {
        self.highlights.style_of(&(x, y))
    }
    pub fn highlights(&self) -> &Highlights<(i64, i64)> {
        &self.highlights
    }
    /// Markers in insertion order.
    pub fn markers(&self) -> impl Iterator<Item = &GridMarker> {
        self.markers.values()
    }
    pub fn marker_at(&self, x: i64, y: i64) -> Option<&GridMarker> {
        self.markers.get(&(x, y))
    }

    pub fn to_json(&self) -> Value {
        json!({
            "width": self.width,
            "height": self.height,
            "rows": self.to_rows(),
            "cells": (0..self.height).map(|y| self.row_ids(y).iter().map(|&i| self.symbol(i)).collect::<Vec<_>>()).collect::<Vec<_>>(),
            "highlights": self.highlights.to_json(),
            "markers": self.markers.values().map(|m| json!([m.x, m.y, m.label, m.style])).collect::<Vec<_>>(),
        })
    }

    fn check_size(width: usize, height: usize) -> Result<(), String> {
        match width.checked_mul(height) {
            Some(n) if n <= MAX_GRID_CELLS => Ok(()),
            _ => Err(format!("grid {width}x{height} exceeds {MAX_GRID_CELLS} cells")),
        }
    }

    fn apply_op(&mut self, op: GridOp) -> Result<(), String> {
        match op {
            GridOp::Set { x, y, v } => {
                let i = self
                    .index(x, y)
                    .ok_or_else(|| format!("set ({x},{y}) out of bounds {}x{}", self.width, self.height))?;
                let id = self.intern(&v);
                self.cells[i] = id;
                if id as usize == self.symbols.len() - 1 {
                    self.maybe_compact();
                }
            }
            GridOp::SetMany { cells } => {
                let mut idx = Vec::with_capacity(cells.len());
                for (x, y, _) in &cells {
                    idx.push(self.index(*x, *y).ok_or_else(|| {
                        format!("set_many ({x},{y}) out of bounds {}x{}", self.width, self.height)
                    })?);
                }
                let before = self.symbols.len();
                for (i, (_, _, v)) in idx.into_iter().zip(cells.iter()) {
                    let id = self.intern(v);
                    self.cells[i] = id;
                }
                if self.symbols.len() != before {
                    self.maybe_compact();
                }
            }
            GridOp::Fill { v } => {
                self.reset_symbols();
                let id = self.intern(&v);
                self.cells.fill(id);
            }
            GridOp::Resize { width, height, fill } => {
                Self::check_size(width, height)?;
                let fid = fill.as_deref().map_or(BLANK, |f| self.intern(f));
                let mut cells = vec![fid; width * height];
                let cw = width.min(self.width);
                for y in 0..height.min(self.height) {
                    cells[y * width..y * width + cw]
                        .copy_from_slice(&self.cells[y * self.width..y * self.width + cw]);
                }
                self.cells = cells;
                self.width = width;
                self.height = height;
                self.maybe_compact();
            }
            GridOp::Highlight { cells, style } => self.highlights.add(&style, cells),
            GridOp::ClearHighlight { style } => self.highlights.clear(style.as_deref()),
            GridOp::Marker { x, y, label, style } => {
                self.markers.shift_remove(&(x, y));
                self.markers.insert((x, y), GridMarker { x, y, label, style });
            }
            GridOp::ClearMarkers => self.markers.clear(),
        }
        Ok(())
    }

    /// Build a fresh grid from snapshot data (props kept).
    fn rebuilt_from(&self, d: GridData) -> Result<Self, String> {
        let mut g = GridState::new(self.props.clone());
        match (d.rows, d.cells) {
            (Some(rows), None) => {
                let height = rows.len();
                let width = rows.iter().map(|r| r.chars().count()).max().unwrap_or(0);
                Self::check_size(width, height)?;
                g.width = width;
                g.height = height;
                g.cells = vec![BLANK; width * height];
                let mut buf = [0u8; 4];
                for (y, r) in rows.iter().enumerate() {
                    for (x, c) in r.chars().enumerate() {
                        let id = g.intern(c.encode_utf8(&mut buf));
                        g.cells[y * width + x] = id;
                    }
                }
            }
            (None, Some(cells)) => {
                let height = cells.len();
                let width = cells.iter().map(|r| r.len()).max().unwrap_or(0);
                Self::check_size(width, height)?;
                g.width = width;
                g.height = height;
                g.cells = vec![BLANK; width * height];
                for (y, r) in cells.iter().enumerate() {
                    for (x, s) in r.iter().enumerate() {
                        let id = g.intern(s);
                        g.cells[y * width + x] = id;
                    }
                }
            }
            (Some(_), Some(_)) => return Err("snapshot: both `rows` and `cells` set".into()),
            (None, None) => return Err("snapshot: one of `rows` or `cells` is required".into()),
        }
        Ok(g)
    }
}

impl ViewState for GridState {
    state_boilerplate!(kinds::GRID);

    fn apply_snapshot(&mut self, data: &Value) -> Result<(), VizError> {
        let d: GridData = de(data).map_err(|m| bad(kinds::GRID, format!("snapshot: {m}")))?;
        *self = self.rebuilt_from(d).map_err(|m| bad(kinds::GRID, m))?;
        Ok(())
    }

    fn apply_patch(&mut self, ops: &[Value]) -> Result<(), VizError> {
        patch_each(kinds::GRID, ops, |op| self.apply_op(de::<GridOp>(op)?))
    }

    fn approx_bytes(&self) -> usize {
        256 + self.cells.capacity() * 4
            + self.symbols.iter().map(|s| 48 + s.len() * 2).sum::<usize>()
            + self.highlights.approx_bytes(16)
            + self.markers.values().map(|m| 64 + m.label.len()).sum::<usize>()
    }
}
