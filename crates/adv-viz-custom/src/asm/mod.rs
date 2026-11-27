//! The `asm` kind: a code listing for a (possibly self-modifying) assembly program, with the
//! pc, registers, per-line execution counts, jump arrows, modified lines and output.
//!
//! * [`protocol`]: the wire shapes (props, snapshot, ops). `GUIDE.md` has the JSON reference.
//! * [`state`]: [`AsmState`], the `ViewState`, and its accessors for renderers.
//! * `tui` / `egui` (features): the renderers.

pub mod protocol;
pub mod state;

#[cfg(feature = "egui")]
pub mod egui;
#[cfg(feature = "tui")]
pub mod tui;

pub use protocol::{AsmOp, AsmProps, AsmSnapshot, DEFAULT_JUMP_OPS, KIND, ProgramLine};
pub use state::{AsmLine, AsmState, Register};

/// Style (through the shared style table) of modified lines.
pub const MODIFIED_STYLE: &str = "#c678dd";

/// Hotness styles by level, from 0 (never executed) to 4 (hottest).
pub const HEAT_STYLES: [&str; 5] = ["dim", "visited", "frontier", "current", "bad"];

/// The `asm` [`adv_viz::ViewKind`] factory.
pub const ASM_KIND: adv_viz::primitives::FnKind =
    adv_viz::primitives::FnKind::new(KIND, |props| Ok(Box::new(AsmState::new(props)?)));
