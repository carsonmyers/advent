//! [`Grid<T>`]: a dense 2D grid (KIT.md §2) that can visualize itself (§4).

use super::geom::{Point, Pos};
use super::text::lines;
use crate::ctx::Ctx;
use crate::views::GridView;
use std::fmt;
use std::ops::Index;

/// A rectangular grid stored row-major. Positions are anything [`Pos`]: `Point`, `(x, y)`.
///
/// After [`Grid::show`], [`Grid::set`] and [`Grid::fill`] also patch the shown view (a clone of a
/// shown grid is not linked). Mutation through [`Grid::get_mut`] bypasses that.
pub struct Grid<T> {
    w: usize,
    h: usize,
    cells: Vec<T>,
    link: Option<Link<T>>,
}

struct Link<T> {
    view: GridView,
    fmt: fn(&T) -> String,
}

impl<T: Clone> Clone for Grid<T> {
    fn clone(&self) -> Self {
        Grid { w: self.w, h: self.h, cells: self.cells.clone(), link: None }
    }
}
impl<T: PartialEq> PartialEq for Grid<T> {
    fn eq(&self, o: &Self) -> bool {
        self.w == o.w && self.h == o.h && self.cells == o.cells
    }
}
impl<T: Eq> Eq for Grid<T> {}
impl<T: std::hash::Hash> std::hash::Hash for Grid<T> {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        (self.w, self.h).hash(state);
        self.cells.hash(state);
    }
}
impl<T: fmt::Debug> fmt::Debug for Grid<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Grid").field("width", &self.w).field("height", &self.h).field("cells", &self.cells).finish()
    }
}

impl<T> Grid<T> {
    /// A `width × height` grid filled with `fill`.
    pub fn new(width: usize, height: usize, fill: T) -> Self
    where
        T: Clone,
    {
        Grid { w: width, h: height, cells: vec![fill; width * height], link: None }
    }
    /// From row-major cells (`cells.len()` must be `width * height`).
    pub fn from_vec(width: usize, height: usize, cells: Vec<T>) -> Self {
        assert_eq!(cells.len(), width * height, "Grid::from_vec: wrong cell count");
        Grid { w: width, h: height, cells, link: None }
    }
    /// From rows; short rows are padded with `pad`.
    pub fn from_rows(rows: Vec<Vec<T>>, pad: T) -> Self
    where
        T: Clone,
    {
        let h = rows.len();
        let w = rows.iter().map(Vec::len).max().unwrap_or(0);
        let mut cells = Vec::with_capacity(w * h);
        for mut r in rows {
            r.resize(w, pad.clone());
            cells.extend(r);
        }
        Grid { w, h, cells, link: None }
    }
    /// Parse text (via [`lines`]) mapping each char; short rows are padded with `f(' ')`.
    pub fn parse_with(text: &str, mut f: impl FnMut(char) -> T) -> Self
    where
        T: Clone,
    {
        let rows: Vec<Vec<T>> = lines(text).into_iter().map(|l| l.chars().map(&mut f).collect()).collect();
        Grid::from_rows(rows, f(' '))
    }

    pub fn width(&self) -> usize {
        self.w
    }
    pub fn height(&self) -> usize {
        self.h
    }
    /// `(width, height)`.
    pub fn dims(&self) -> (usize, usize) {
        (self.w, self.h)
    }
    pub fn in_bounds(&self, p: impl Pos) -> bool {
        let (x, y) = p.xy();
        x >= 0 && y >= 0 && (x as usize) < self.w && (y as usize) < self.h
    }
    #[inline]
    fn idx(&self, p: impl Pos) -> Option<usize> {
        let (x, y) = p.xy();
        (x >= 0 && y >= 0 && (x as usize) < self.w && (y as usize) < self.h).then(|| y as usize * self.w + x as usize)
    }
    /// The cell, or `None` outside the bounds.
    pub fn get(&self, p: impl Pos) -> Option<&T> {
        self.idx(p).map(|i| &self.cells[i])
    }
    /// Mutable access. **Not instrumented**: use [`Grid::set`] on shown grids.
    pub fn get_mut(&mut self, p: impl Pos) -> Option<&mut T> {
        self.idx(p).map(|i| &mut self.cells[i])
    }
    /// Both coordinates taken modulo the size (negatives wrap). Panics on an empty grid.
    pub fn get_wrap(&self, p: impl Pos) -> &T {
        let (x, y) = p.xy();
        let x = x.rem_euclid(self.w as i64) as usize;
        let y = y.rem_euclid(self.h as i64) as usize;
        &self.cells[y * self.w + x]
    }
    /// Set a cell (patches the shown view, if any). Panics outside the bounds.
    pub fn set(&mut self, p: impl Pos, v: T) {
        let (x, y) = p.xy();
        let i = self.idx((x, y)).unwrap_or_else(|| panic!("Grid::set({x}, {y}) outside {}x{}", self.w, self.h));
        if let Some(l) = &self.link {
            l.view.set((x, y), (l.fmt)(&v));
        }
        self.cells[i] = v;
    }
    /// Set a cell if in bounds; returns whether it was.
    pub fn try_set(&mut self, p: impl Pos, v: T) -> bool {
        let p = p.point();
        if self.in_bounds(p) {
            self.set(p, v);
            true
        } else {
            false
        }
    }
    /// Set every cell (patches the shown view, if any).
    pub fn fill(&mut self, v: T)
    where
        T: Clone,
    {
        if let Some(l) = &self.link {
            l.view.fill((l.fmt)(&v));
        }
        self.cells.iter_mut().for_each(|c| *c = v.clone());
    }
    /// First position holding `v`, row-major.
    pub fn find(&self, v: &T) -> Option<Point>
    where
        T: PartialEq,
    {
        self.cells.iter().position(|c| c == v).map(|i| self.pos_of(i))
    }
    /// All positions holding `v`, row-major.
    pub fn find_all(&self, v: &T) -> Vec<Point>
    where
        T: PartialEq,
    {
        self.cells.iter().enumerate().filter(|(_, c)| *c == v).map(|(i, _)| self.pos_of(i)).collect()
    }
    /// First position whose cell satisfies `f`.
    pub fn position(&self, mut f: impl FnMut(&T) -> bool) -> Option<Point> {
        self.cells.iter().position(&mut f).map(|i| self.pos_of(i))
    }
    pub fn count(&self, v: &T) -> usize
    where
        T: PartialEq,
    {
        self.cells.iter().filter(|c| *c == v).count()
    }
    fn pos_of(&self, i: usize) -> Point {
        Point::new((i % self.w) as i64, (i / self.w) as i64)
    }
    /// In-bounds neighbors in the order N, E, S, W. The iterator does not borrow the grid.
    pub fn neighbors4(&self, p: impl Pos) -> Neighbors<4> {
        Neighbors { pts: p.point().neighbors4(), i: 0, w: self.w as i64, h: self.h as i64 }
    }
    /// In-bounds neighbors in the order N, NE, E, SE, S, SW, W, NW.
    pub fn neighbors8(&self, p: impl Pos) -> Neighbors<8> {
        Neighbors { pts: p.point().neighbors8(), i: 0, w: self.w as i64, h: self.h as i64 }
    }
    /// Rows as slices.
    pub fn rows(&self) -> impl Iterator<Item = &[T]> {
        (0..self.h).map(move |y| &self.cells[y * self.w..(y + 1) * self.w])
    }
    /// One row.
    pub fn row(&self, y: usize) -> &[T] {
        &self.cells[y * self.w..(y + 1) * self.w]
    }
    /// Columns (copied).
    pub fn cols(&self) -> Vec<Vec<T>>
    where
        T: Clone,
    {
        (0..self.w).map(|x| (0..self.h).map(|y| self.cells[y * self.w + x].clone()).collect()).collect()
    }
    /// One column (copied).
    pub fn col(&self, x: usize) -> Vec<T>
    where
        T: Clone,
    {
        (0..self.h).map(|y| self.cells[y * self.w + x].clone()).collect()
    }
    /// All positions, row-major.
    pub fn positions(&self) -> impl Iterator<Item = Point> + use<T> {
        let (w, h) = (self.w, self.h);
        (0..h).flat_map(move |y| (0..w).map(move |x| Point::new(x as i64, y as i64)))
    }
    /// `(position, cell)` pairs, row-major.
    pub fn iter(&self) -> impl Iterator<Item = (Point, &T)> {
        self.positions().zip(self.cells.iter())
    }
    /// The cells, row-major.
    pub fn cells(&self) -> &[T] {
        &self.cells
    }
    /// Swap rows and columns.
    pub fn transpose(&self) -> Grid<T>
    where
        T: Clone,
    {
        let cells = (0..self.w)
            .flat_map(|x| (0..self.h).map(move |y| (x, y)))
            .map(|(x, y)| self.cells[y * self.w + x].clone())
            .collect();
        Grid::from_vec(self.h, self.w, cells)
    }
    /// Rotate 90° clockwise.
    pub fn rotate_cw(&self) -> Grid<T>
    where
        T: Clone,
    {
        // new[y][x] = old[h-1-x][y]; new width = h, height = w
        let (w, h) = (self.w, self.h);
        let cells = (0..w)
            .flat_map(|ny| (0..h).map(move |nx| (nx, ny)))
            .map(|(nx, ny)| self.cells[(h - 1 - nx) * w + ny].clone())
            .collect();
        Grid::from_vec(h, w, cells)
    }
    /// Rotate 90° counter-clockwise.
    pub fn rotate_ccw(&self) -> Grid<T>
    where
        T: Clone,
    {
        // new[y][x] = old[x][w-1-y]
        let (w, h) = (self.w, self.h);
        let cells = (0..w)
            .flat_map(|ny| (0..h).map(move |nx| (nx, ny)))
            .map(|(nx, ny)| self.cells[nx * w + (w - 1 - ny)].clone())
            .collect();
        Grid::from_vec(h, w, cells)
    }
    /// Map every cell.
    pub fn map<U>(&self, f: impl FnMut(&T) -> U) -> Grid<U> {
        Grid { w: self.w, h: self.h, cells: self.cells.iter().map(f).collect(), link: None }
    }

    /// Declare a `grid` view `id` showing this grid and link it: later [`Grid::set`]/[`Grid::fill`]
    /// calls patch the view (each patch emitted at verbosity ≥ 3; at 2 the view is re-sent at the
    /// next frame). Below verbosity 2 this does nothing. Returns the view handle for highlights,
    /// markers, `.title(..)` and `.palette(..)`.
    pub fn show(&mut self, ctx: &Ctx, id: &str) -> GridView
    where
        T: fmt::Display,
    {
        let view = ctx.grid_cells(id, self.rows().map(|r| r.iter().map(|c| c.to_string()).collect::<Vec<_>>()));
        if view.enabled() {
            self.link = Some(Link { view: view.clone(), fmt: |v| v.to_string() });
        }
        view
    }
    /// The linked view, if shown.
    pub fn view(&self) -> Option<&GridView> {
        self.link.as_ref().map(|l| &l.view)
    }
    /// Stop patching the shown view.
    pub fn unlink(&mut self) {
        self.link = None;
    }
}

/// Iterator over the in-bounds neighbors of a cell (see [`Grid::neighbors4`]).
#[derive(Debug, Clone)]
pub struct Neighbors<const N: usize> {
    pts: [Point; N],
    i: usize,
    w: i64,
    h: i64,
}

impl<const N: usize> Iterator for Neighbors<N> {
    type Item = Point;
    fn next(&mut self) -> Option<Point> {
        while self.i < N {
            let q = self.pts[self.i];
            self.i += 1;
            if q.x >= 0 && q.y >= 0 && q.x < self.w && q.y < self.h {
                return Some(q);
            }
        }
        None
    }
}

impl<T, P: Pos> Index<P> for Grid<T> {
    type Output = T;
    fn index(&self, p: P) -> &T {
        let (x, y) = p.xy();
        self.get((x, y)).unwrap_or_else(|| panic!("Grid index ({x}, {y}) outside {}x{}", self.w, self.h))
    }
}

/// Rows joined with `\n`, each row's cells concatenated.
impl<T: fmt::Display> fmt::Display for Grid<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (y, row) in self.rows().enumerate() {
            if y > 0 {
                f.write_str("\n")?;
            }
            for c in row {
                write!(f, "{c}")?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use crate::kit::grid;

    #[test]
    fn rotations() {
        let g = grid("abc\ndef\n");
        assert_eq!(g.transpose().to_string(), "ad\nbe\ncf");
        assert_eq!(g.rotate_cw().to_string(), "da\neb\nfc");
        assert_eq!(g.rotate_ccw().to_string(), "cf\nbe\nad");
        assert_eq!(g.rotate_cw().rotate_ccw(), g);
        assert_eq!(*g.get_wrap((-1, 5)), 'f');
        assert_eq!(g[(1, 1)], 'e');
    }
}
