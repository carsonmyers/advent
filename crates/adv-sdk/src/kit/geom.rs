//! Geometry: [`Point`], [`Dir`], [`manhattan`] (KIT.md §2).

use std::cmp::Ordering;
use std::fmt;
use std::ops::{Add, AddAssign, Mul, Neg, Sub, SubAssign};

/// A 2D integer point / vector. `x` = column, `y` = row (growing downward).
///
/// Ordered as `(y, x)` (row-major), so sorting points gives reading order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Point {
    pub x: i64,
    pub y: i64,
}

/// Alias: the same type used as a displacement.
pub type Vec2 = Point;

impl Point {
    pub const ORIGIN: Point = Point { x: 0, y: 0 };

    pub const fn new(x: i64, y: i64) -> Self {
        Point { x, y }
    }
    pub fn manhattan(self, other: Point) -> i64 {
        (self.x - other.x).abs() + (self.y - other.y).abs()
    }
    /// The 4 neighbors in the order N, E, S, W.
    pub fn neighbors4(self) -> [Point; 4] {
        Dir::ALL.map(|d| self + d.delta())
    }
    /// The 8 neighbors in the order N, NE, E, SE, S, SW, W, NW.
    pub fn neighbors8(self) -> [Point; 8] {
        DELTAS8.map(|d| self + d)
    }
    /// One step in a direction.
    pub fn step(self, d: Dir) -> Point {
        self + d.delta()
    }
    /// `(x, y)` as `usize`, if both are non-negative.
    pub fn to_usize(self) -> Option<(usize, usize)> {
        Some((usize::try_from(self.x).ok()?, usize::try_from(self.y).ok()?))
    }
    /// Rotate a vector 90° clockwise (screen coordinates, y down).
    pub fn rot_cw(self) -> Point {
        Point::new(-self.y, self.x)
    }
    /// Rotate a vector 90° counter-clockwise (screen coordinates, y down).
    pub fn rot_ccw(self) -> Point {
        Point::new(self.y, -self.x)
    }
    /// Component-wise sign.
    pub fn signum(self) -> Point {
        Point::new(self.x.signum(), self.y.signum())
    }
}

const DELTAS8: [Point; 8] = [
    Point::new(0, -1),
    Point::new(1, -1),
    Point::new(1, 0),
    Point::new(1, 1),
    Point::new(0, 1),
    Point::new(-1, 1),
    Point::new(-1, 0),
    Point::new(-1, -1),
];

impl Ord for Point {
    fn cmp(&self, o: &Self) -> Ordering {
        (self.y, self.x).cmp(&(o.y, o.x))
    }
}
impl PartialOrd for Point {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}

impl Add for Point {
    type Output = Point;
    fn add(self, o: Point) -> Point {
        Point::new(self.x + o.x, self.y + o.y)
    }
}
impl Sub for Point {
    type Output = Point;
    fn sub(self, o: Point) -> Point {
        Point::new(self.x - o.x, self.y - o.y)
    }
}
impl Mul<i64> for Point {
    type Output = Point;
    fn mul(self, k: i64) -> Point {
        Point::new(self.x * k, self.y * k)
    }
}
impl Neg for Point {
    type Output = Point;
    fn neg(self) -> Point {
        Point::new(-self.x, -self.y)
    }
}
impl AddAssign for Point {
    fn add_assign(&mut self, o: Point) {
        *self = *self + o;
    }
}
impl SubAssign for Point {
    fn sub_assign(&mut self, o: Point) {
        *self = *self - o;
    }
}
impl Add<Dir> for Point {
    type Output = Point;
    fn add(self, d: Dir) -> Point {
        self + d.delta()
    }
}
impl AddAssign<Dir> for Point {
    fn add_assign(&mut self, d: Dir) {
        *self = *self + d.delta();
    }
}
impl From<(i64, i64)> for Point {
    fn from((x, y): (i64, i64)) -> Self {
        Point::new(x, y)
    }
}
impl From<(i32, i32)> for Point {
    fn from((x, y): (i32, i32)) -> Self {
        Point::new(x as i64, y as i64)
    }
}
impl From<(usize, usize)> for Point {
    fn from((x, y): (usize, usize)) -> Self {
        Point::new(x as i64, y as i64)
    }
}
impl From<Point> for (i64, i64) {
    fn from(p: Point) -> Self {
        (p.x, p.y)
    }
}
impl fmt::Display for Point {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "({}, {})", self.x, self.y)
    }
}

/// Anything usable as a grid position: [`Point`], `(i64, i64)`, `(i32, i32)`, `(usize, usize)`.
pub trait Pos {
    fn xy(self) -> (i64, i64);
    fn point(self) -> Point
    where
        Self: Sized,
    {
        let (x, y) = self.xy();
        Point::new(x, y)
    }
}
impl Pos for Point {
    fn xy(self) -> (i64, i64) {
        (self.x, self.y)
    }
}
impl Pos for (i64, i64) {
    fn xy(self) -> (i64, i64) {
        self
    }
}
impl Pos for (i32, i32) {
    fn xy(self) -> (i64, i64) {
        (self.0 as i64, self.1 as i64)
    }
}
impl Pos for (usize, usize) {
    fn xy(self) -> (i64, i64) {
        (self.0 as i64, self.1 as i64)
    }
}
impl<P: Pos + Copy> Pos for &P {
    fn xy(self) -> (i64, i64) {
        (*self).xy()
    }
}

/// Manhattan distance.
pub fn manhattan(a: impl Pos, b: impl Pos) -> i64 {
    a.point().manhattan(b.point())
}

/// A compass direction. `delta()`: N = (0,-1), E = (1,0), S = (0,1), W = (-1,0).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Dir {
    N,
    E,
    S,
    W,
}

impl Dir {
    /// N, E, S, W (clockwise).
    pub const ALL: [Dir; 4] = [Dir::N, Dir::E, Dir::S, Dir::W];

    pub fn delta(self) -> Point {
        match self {
            Dir::N => Point::new(0, -1),
            Dir::E => Point::new(1, 0),
            Dir::S => Point::new(0, 1),
            Dir::W => Point::new(-1, 0),
        }
    }
    pub fn turn_right(self) -> Dir {
        Dir::ALL[(self as usize + 1) % 4]
    }
    pub fn turn_left(self) -> Dir {
        Dir::ALL[(self as usize + 3) % 4]
    }
    pub fn reverse(self) -> Dir {
        Dir::ALL[(self as usize + 2) % 4]
    }
    /// Accepts `^>v<`, `URDL` and `NESW` (letters case-insensitive).
    pub fn from_char(c: char) -> Option<Dir> {
        Some(match c {
            '^' => Dir::N,
            '>' => Dir::E,
            'v' | 'V' => Dir::S,
            '<' => Dir::W,
            _ => match c.to_ascii_uppercase() {
                'U' | 'N' => Dir::N,
                'R' | 'E' => Dir::E,
                'D' | 'S' => Dir::S,
                'L' | 'W' => Dir::W,
                _ => return None,
            },
        })
    }
    /// `N`/`E`/`S`/`W`.
    pub fn to_char(self) -> char {
        ['N', 'E', 'S', 'W'][self as usize]
    }
    /// `^`/`>`/`v`/`<`.
    pub fn arrow(self) -> char {
        ['^', '>', 'v', '<'][self as usize]
    }
}

impl fmt::Display for Dir {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.to_char())
    }
}
