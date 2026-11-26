//! # adv-watch
//!
//! Watches solution roots and reports solution-level changes. **Contract (wave 0); WP 1b.**
//!
//! * Debounce ~150 ms (configurable).
//! * A changed path is mapped to the owning solution (deepest manifest dir containing it), then
//!   filtered by that manifest's `watch.include` / `watch.exclude` globs and .gitignore, plus the
//!   always-ignored dirs `target/`, `node_modules/`, `.git/`, `__pycache__/`, `.adv/`.
//! * Any create/remove/rename of an `adv.toml` (or a change to one) emits `ManifestsChanged`
//!   (the consumer re-runs discovery and then calls [`Watcher::set_registry`]).

use adv_core::{Registry, SolutionId};
use std::path::PathBuf;
use std::time::Duration;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WatchEvent {
    /// Source files of these solutions changed (deduplicated within one debounce window).
    SolutionsChanged(Vec<SolutionId>),
    ManifestsChanged,
    Error(String),
}

#[derive(Debug, Clone)]
pub struct WatchConfig {
    pub roots: Vec<PathBuf>,
    pub debounce: Duration,
}

impl Default for WatchConfig {
    fn default() -> Self {
        Self { roots: vec![], debounce: Duration::from_millis(150) }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum WatchError {
    #[error("notify: {0}")]
    Notify(String),
}

/// Running watcher; stops when dropped.
pub struct Watcher {
    _private: (),
}

impl Watcher {
    /// Start watching. Events are sent on `tx` (never blocks the notify thread). **WP 1b.**
    pub fn start(
        config: WatchConfig,
        registry: Registry,
        tx: tokio::sync::mpsc::UnboundedSender<WatchEvent>,
    ) -> Result<Self, WatchError> {
        let _ = (config, registry, tx);
        todo!("WP 1b: Watcher::start")
    }

    /// Replace the registry used for path → solution mapping. **WP 1b.**
    pub fn set_registry(&self, registry: Registry) {
        let _ = registry;
        todo!("WP 1b: Watcher::set_registry")
    }
}
