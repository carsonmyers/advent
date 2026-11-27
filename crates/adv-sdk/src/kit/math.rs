//! Number theory, polygon geometry, binary search, cycles and memoization (KIT.md §3).

use super::geom::Pos;
use super::hash::FastMap;
use std::hash::Hash;

/// Greatest common divisor (non-negative).
pub fn gcd(a: i64, b: i64) -> i64 {
    let (mut a, mut b) = (a.unsigned_abs(), b.unsigned_abs());
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a as i64
}

fn gcd128(mut a: i128, mut b: i128) -> i128 {
    a = a.abs();
    b = b.abs();
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

/// Least common multiple of all values (non-negative; 1 for an empty list, 0 if any is 0).
/// Panics if the result does not fit in `i64`.
pub fn lcm(values: &[i64]) -> i64 {
    let mut acc: i128 = 1;
    for &v in values {
        let v = (v as i128).abs();
        if v == 0 {
            return 0;
        }
        acc = acc / gcd128(acc, v) * v;
    }
    i64::try_from(acc).unwrap_or_else(|_| panic!("lcm overflows i64: {acc}"))
}

/// Extended Euclid: `(g, x, y)` with `a*x + b*y = g = gcd(a, b)`.
pub fn egcd(a: i128, b: i128) -> (i128, i128, i128) {
    if b == 0 {
        if a < 0 { (-a, -1, 0) } else { (a, 1, 0) }
    } else {
        let (g, x, y) = egcd(b, a.rem_euclid(b));
        (g, y, x - a.div_euclid(b) * y)
    }
}

/// Modular inverse of `a` mod `m` (`m > 0`), if `gcd(a, m) = 1`.
pub fn mod_inv(a: i64, m: i64) -> Option<i64> {
    let (g, x, _) = egcd((a as i128).rem_euclid(m as i128), m as i128);
    (g == 1).then(|| x.rem_euclid(m as i128) as i64)
}

/// `base^exp mod m` (`m > 0`).
pub fn mod_pow(base: i64, mut exp: u64, m: i64) -> i64 {
    let m = m as i128;
    let mut b = (base as i128).rem_euclid(m);
    let mut r: i128 = 1 % m;
    while exp > 0 {
        if exp & 1 == 1 {
            r = r * b % m;
        }
        b = b * b % m;
        exp >>= 1;
    }
    r as i64
}

/// Generalized Chinese remainder theorem (moduli need not be coprime). Returns `(x, M)` with `x`
/// the smallest non-negative solution and `M` the combined modulus, or `None` if there is no
/// solution. Computed in `i128`; panics if `M` does not fit in `i64`.
pub fn crt(residues: &[i64], moduli: &[i64]) -> Option<(i64, i64)> {
    assert_eq!(residues.len(), moduli.len(), "crt: residues and moduli differ in length");
    let (mut x, mut m): (i128, i128) = (0, 1);
    for (&r, &mi) in residues.iter().zip(moduli) {
        let mi = (mi as i128).abs();
        assert!(mi > 0, "crt: modulus must be non-zero");
        let r = (r as i128).rem_euclid(mi);
        let (g, p, _) = egcd(m, mi);
        if (r - x).rem_euclid(g) != 0 {
            return None;
        }
        let step = mi / g;
        let k = ((r - x) / g % step * (p % step)).rem_euclid(step);
        x += m * k;
        m *= step;
        x = x.rem_euclid(m);
    }
    let m64 = i64::try_from(m).unwrap_or_else(|_| panic!("crt: combined modulus overflows i64: {m}"));
    Some((x as i64, m64))
}

/// Twice the signed area (positive for counter-clockwise in math orientation).
fn twice_area<P: Pos + Copy>(points: &[P]) -> i128 {
    let n = points.len();
    let mut s: i128 = 0;
    for i in 0..n {
        let (x1, y1) = points[i].xy();
        let (x2, y2) = points[(i + 1) % n].xy();
        s += x1 as i128 * y2 as i128 - x2 as i128 * y1 as i128;
    }
    s
}

/// Absolute polygon area; vertices in order.
pub fn shoelace<P: Pos + Copy>(points: &[P]) -> f64 {
    twice_area(points).abs() as f64 / 2.0
}

/// Lattice-point counts of a lattice polygon (Pick's theorem).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LatticePoints {
    /// Points strictly inside.
    pub interior: i64,
    /// Points on the boundary.
    pub boundary: i64,
}

/// Interior and boundary lattice points of the polygon with these vertices.
pub fn lattice_points<P: Pos + Copy>(points: &[P]) -> LatticePoints {
    let n = points.len();
    let mut b: i64 = 0;
    for i in 0..n {
        let (x1, y1) = points[i].xy();
        let (x2, y2) = points[(i + 1) % n].xy();
        b += gcd(x2 - x1, y2 - y1);
    }
    let a2 = twice_area(points).abs() as i64;
    LatticePoints { interior: (a2 - b + 2) / 2, boundary: b }
}

/// The first `x` in `[lo, hi)` with `pred(x)` true (`pred` monotone), or `hi` if none.
pub fn binary_search(mut lo: i64, mut hi: i64, mut pred: impl FnMut(i64) -> bool) -> i64 {
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        if pred(mid) {
            hi = mid;
        } else {
            lo = mid + 1;
        }
    }
    lo
}

/// `(mu, lambda)`: the index of the first state that repeats and the cycle length, found by
/// hashing every state.
pub fn find_cycle<S: Clone + Eq + Hash>(start: S, mut step: impl FnMut(&S) -> S) -> (usize, usize) {
    let mut seen: FastMap<S, usize> = FastMap::default();
    let mut cur = start;
    let mut i = 0;
    loop {
        if let Some(&mu) = seen.get(&cur) {
            return (mu, i - mu);
        }
        let next = step(&cur);
        seen.insert(cur, i);
        cur = next;
        i += 1;
    }
}

/// The state after `n` steps, skipping ahead once a cycle is found.
pub fn nth_state<S: Clone + Eq + Hash>(start: S, mut step: impl FnMut(&S) -> S, n: u64) -> S {
    let mut seen: FastMap<S, usize> = FastMap::default();
    let mut history: Vec<S> = vec![];
    let mut cur = start;
    let mut i: u64 = 0;
    loop {
        if i == n {
            return cur;
        }
        if let Some(&mu) = seen.get(&cur) {
            let lambda = history.len() - mu;
            let k = mu + ((n - mu as u64) % lambda as u64) as usize;
            return history.swap_remove(k);
        }
        let next = step(&cur);
        seen.insert(cur.clone(), history.len());
        history.push(cur);
        cur = next;
        i += 1;
    }
}

/// A memoized recursive function. Build with [`memoize`].
pub struct Memo<K, V, F> {
    f: F,
    cache: FastMap<K, V>,
}

/// Memoize a recursive function. The closure receives `rec` (call it for sub-problems) and the
/// key:
///
/// ```
/// use adv_sdk::kit::memoize;
/// let mut fib = memoize(|rec: &mut dyn FnMut(u64) -> u64, n: u64| if n < 2 { n } else { rec(n - 1) + rec(n - 2) });
/// assert_eq!(fib.get(90), 2880067194370816120);
/// ```
pub fn memoize<K, V, F>(f: F) -> Memo<K, V, F>
where
    K: Clone + Eq + Hash,
    V: Clone,
    F: Fn(&mut dyn FnMut(K) -> V, K) -> V,
{
    Memo { f, cache: FastMap::default() }
}

impl<K, V, F> Memo<K, V, F>
where
    K: Clone + Eq + Hash,
    V: Clone,
    F: Fn(&mut dyn FnMut(K) -> V, K) -> V,
{
    pub fn get(&mut self, k: K) -> V {
        call(&self.f, &mut self.cache, k)
    }
    /// The results computed so far.
    pub fn cache(&self) -> &FastMap<K, V> {
        &self.cache
    }
    pub fn clear(&mut self) {
        self.cache.clear();
    }
}

fn call<K, V, F>(f: &F, cache: &mut FastMap<K, V>, k: K) -> V
where
    K: Clone + Eq + Hash,
    V: Clone,
    F: Fn(&mut dyn FnMut(K) -> V, K) -> V,
{
    if let Some(v) = cache.get(&k) {
        return v.clone();
    }
    let v = f(&mut |k2| call(f, cache, k2), k.clone());
    cache.insert(k, v.clone());
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn number_theory() {
        assert_eq!(gcd(84, -36), 12);
        assert_eq!(gcd(0, 0), 0);
        assert_eq!(lcm(&[4, 6, 10]), 60);
        assert_eq!(crt(&[2, 3, 2], &[3, 5, 7]), Some((23, 105)));
        assert_eq!(crt(&[2, 4], &[6, 8]), Some((20, 24)));
        assert_eq!(crt(&[1, 2], &[4, 6]), None);
        assert_eq!(crt(&[-1], &[5]), Some((4, 5)));
        assert_eq!(mod_inv(3, 7), Some(5));
        assert_eq!(mod_pow(2, 10, 1000), 24);
    }

    #[test]
    fn cycles() {
        let step = |x: &i64| x * 3 % 14;
        assert_eq!(find_cycle(1, step), (0, 6));
        assert_eq!(nth_state(1, step, 1_000_000_000_000), 11);
        assert_eq!(nth_state(1, step, 2), 9);
    }
}
