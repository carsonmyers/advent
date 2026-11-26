//! Built-in primitive view states, one per kind in `adv_protocol::views::kinds`.
//! **WP 1e** defines the public state structs (e.g. `GridState`, `ArrayState`, ...) that renderers
//! downcast to, implements `ViewKind`/`ViewState` for each, and registers them here.

use crate::KindRegistry;

/// Register every built-in primitive. **WP 1e.**
pub fn register_builtin(registry: &mut KindRegistry) {
    let _ = registry;
}
