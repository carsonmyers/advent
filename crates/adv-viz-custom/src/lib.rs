//! # adv-viz-custom
//!
//! Custom (non-primitive) view kinds: bespoke state and renderers for structures the primitives
//! don't cover. Front ends call the `register_*` functions after building their builtin
//! registries. **Contract (wave 0); `asm` kind WP 3c.**
//!
//! Adding a custom kind: implement `adv_viz::ViewKind` + `ViewState` for its state, a
//! `TuiRenderer` (feature `tui`) and an `EguiRenderer` (feature `egui`), and register all three
//! below. Solutions use it with `ctx.custom("<kind>", id, props)` and kind-specific ops.
//! `GUIDE.md` in this crate is the end-to-end tutorial, with [`asm`] as the worked example.

use adv_viz::KindRegistry;
use std::sync::Arc;

pub mod asm;

/// Names of every custom kind this crate registers.
pub const KINDS: &[&str] = &[asm::KIND];

/// Register custom view kinds (state factories): `asm`.
pub fn register_kinds(registry: &mut KindRegistry) {
    registry.register(Arc::new(asm::ASM_KIND));
}

/// Register custom TUI renderers: `asm`.
#[cfg(feature = "tui")]
pub fn register_tui(registry: &mut adv_viz_tui::TuiRegistry) {
    registry.register(Arc::new(asm::tui::AsmTui));
}

/// Register custom egui renderers: `asm`.
#[cfg(feature = "egui")]
pub fn register_egui(registry: &mut adv_viz_egui::EguiRegistry) {
    registry.register(Arc::new(asm::egui::AsmEgui));
}
