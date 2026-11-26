//! # adv-protocol
//!
//! The contract between the adv companion and solution programs written in any language.
//!
//! * [`invocation`] — how a solution is started: command-line flags and `ADV_*` environment variables.
//! * [`message`] — what a solution prints: one JSON object per stdout line, tagged with `"$adv"`.
//! * [`views`] — the data schemas (props / snapshot / patch ops) of the built-in view primitives.
//! * [`codec`] — line parsing, encoding, and the answer-resolution rules ([`codec::OutputCollector`]).
//!
//! See `GUIDE.md` in this crate for the full prose specification.

pub mod codec;
pub mod invocation;
pub mod message;
pub mod views;

pub use codec::{encode, parse_line, Line, OutputCollector};
pub use invocation::{Format, InputKind, Invocation, InvocationError};
pub use message::{LayoutNode, LogLevel, Message, SplitDir};

/// Protocol version spoken by this crate. Sent by SDKs in [`Message::Hello`].
pub const PROTOCOL_VERSION: u32 = 1;

/// JSON key that marks a stdout line as a protocol message.
pub const TAG: &str = "$adv";
