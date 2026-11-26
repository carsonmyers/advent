//! # adv-viz-custom
//!
//! Custom (non-primitive) view kinds — bespoke state + renderers for structures the primitives
//! don't cover. Front ends call the `register_*` functions after building their builtin
//! registries. **Contract (wave 0); `asm` kind WP 3c.**
//!
//! Adding a custom kind: implement `adv_viz::ViewKind` + `ViewState` for its state, a
//! `TuiRenderer` (feature `tui`) and an `EguiRenderer` (feature `egui`), and register all three
//! below. Solutions use it with `ctx.custom("<kind>", id, props)` and kind-specific ops.

use adv_viz::KindRegistry;

/// Register custom view kinds (state factories). **WP 3c.**
pub fn register_kinds(registry: &mut KindRegistry) {
    let _ = registry;
}

/// Register custom TUI renderers. **WP 3c.**
#[cfg(feature = "tui")]
pub fn register_tui(registry: &mut adv_viz_tui::TuiRegistry) {
    let _ = registry;
}

/// Register custom egui renderers. **WP 3c.**
#[cfg(feature = "egui")]
pub fn register_egui(registry: &mut adv_viz_egui::EguiRegistry) {
    let _ = registry;
}
