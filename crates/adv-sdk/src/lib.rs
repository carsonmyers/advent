//! # adv-sdk
//!
//! Rust SDK for adv puzzle solutions. **Skeleton (wave 0); WP 1f.**
//!
//! * Protocol layer: argument parsing (`adv_protocol::Invocation`), stdin input, a `Ctx` with
//!   `log` / `progress` / `value` / view handles (`grid`, `array`, `map`, `tree`, `graph`, `code`,
//!   `memory`, `series`, `text`, `custom`) / `frame`, and `run(part1, part2)`.
//! * [`kit`]: input shaping, data structures and algorithms — API defined by `sdk/spec/KIT.md`,
//!   behavior pinned by `sdk/spec/kit/*.json` conformance cases.

pub use adv_protocol as protocol;

pub mod kit {
    //! Puzzle utility kit. **WP 1f.**
}
