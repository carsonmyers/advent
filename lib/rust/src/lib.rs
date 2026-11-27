//! # adv-user: your own puzzle library
//!
//! This crate is **yours**. Every Rust solution scaffolded from `templates/rust` depends on it
//! (`adv-user = { path = ".../lib/rust" }`) and imports it with `use adv_user::*;`, so a helper
//! you write here while solving one day is available in every other solution.
//!
//! The adv kit (`adv_sdk::kit`) already covers the common things: input shaping, `Grid`, `Point`,
//! searches, number theory. Put the rest here: your favourite parsing shortcuts, an Intcode VM, a
//! hex-grid type, a bit-set... Keep it dependency-free, or add dependencies to this crate's
//! `Cargo.toml` (solutions pick them up automatically).
//!
//! Run its tests with `cargo test` in `lib/rust`.

/// The decimal digits of `n`, most significant first (`0` gives `[0]`).
///
/// ```
/// assert_eq!(adv_user::digits(1205), vec![1, 2, 0, 5]);
/// ```
pub fn digits(mut n: u64) -> Vec<u8> {
    let mut d = vec![(n % 10) as u8];
    n /= 10;
    while n > 0 {
        d.push((n % 10) as u8);
        n /= 10;
    }
    d.reverse();
    d
}

#[cfg(test)]
mod tests {
    #[test]
    fn digits() {
        assert_eq!(super::digits(0), vec![0]);
        assert_eq!(super::digits(907), vec![9, 0, 7]);
    }
}
