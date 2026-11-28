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
//! * Only real content changes count: metadata-only events are dropped, and a modified (or
//!   re-created) watched file whose content hash matches the last known one is skipped, so an
//!   editor saving unchanged files on focus change triggers nothing.
//!
//! The mapping logic lives in [`filter::PathFilter`] (pure, unit-tested); this module is the
//! notify plumbing. See `GUIDE.md`.

mod cache;
pub mod filter;
mod path;

pub use filter::{ALWAYS_IGNORED_DIRS, ChangeKind, Hit, PathFilter};

use adv_core::{Registry, SolutionId};
use cache::ContentCache;
use notify_debouncer_full::notify::event::{ModifyKind, RenameMode};
use notify_debouncer_full::notify::{EventKind, RecommendedWatcher, RecursiveMode};
use notify_debouncer_full::{DebounceEventResult, DebouncedEvent, RecommendedCache};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, RwLock, Weak};
use std::time::Duration;
use tokio::sync::mpsc::UnboundedSender;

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

type Debouncer = notify_debouncer_full::Debouncer<RecommendedWatcher, RecommendedCache>;
type SharedDebouncer = Arc<Mutex<Option<Debouncer>>>;

/// A configured root that did not exist at start. Its nearest existing ancestor is watched
/// non-recursively until the root appears.
struct PendingRoot {
    root: PathBuf,
    watched_ancestor: Option<PathBuf>,
}

struct Shared {
    roots: Vec<PathBuf>,
    tx: UnboundedSender<WatchEvent>,
    state: RwLock<State>,
    pending: Mutex<Vec<PendingRoot>>,
    /// Last known content hashes of watched files. Locked briefly, never while reading files.
    cache: Mutex<ContentCache>,
}

struct State {
    registry: Registry,
    filter: PathFilter,
}

impl Shared {
    fn send(&self, ev: WatchEvent) {
        // Unbounded: never blocks. A closed receiver just means nobody listens any more.
        let _ = self.tx.send(ev);
    }

    fn build_filter(&self, registry: &Registry) -> PathFilter {
        let filter = PathFilter::new(&self.roots, registry);
        for e in filter.errors() {
            self.send(WatchEvent::Error(e.clone()));
        }
        filter
    }

    fn has_pending(&self) -> bool {
        !self.pending.lock().unwrap_or_else(|e| e.into_inner()).is_empty()
    }
}

/// Running watcher; stops when dropped.
pub struct Watcher {
    shared: Arc<Shared>,
    debouncer: SharedDebouncer,
}

impl Watcher {
    /// Start watching. Events are sent on `tx` (never blocks the notify thread). **WP 1b.**
    ///
    /// Each existing root is watched recursively; failing to watch one is an error. A root that
    /// does not exist yet is not an error: its nearest existing ancestor is watched
    /// non-recursively, and once the root appears it is watched recursively and
    /// `ManifestsChanged` is sent (so the consumer rediscovers whatever arrived with it).
    pub fn start(
        config: WatchConfig,
        registry: Registry,
        tx: tokio::sync::mpsc::UnboundedSender<WatchEvent>,
    ) -> Result<Self, WatchError> {
        let roots: Vec<PathBuf> = config.roots.iter().map(|r| path::canonicalize_lenient(r)).collect();
        let shared = Arc::new(Shared {
            roots: roots.clone(),
            tx,
            state: RwLock::new(State {
                registry: Registry::default(),
                filter: PathFilter::new(&[], &Registry::default()),
            }),
            pending: Mutex::new(Vec::new()),
            cache: Mutex::new(ContentCache::default()),
        });
        let filter = shared.build_filter(&registry);
        *shared.cache.lock().unwrap_or_else(|e| e.into_inner()) = ContentCache::seed(&filter);
        *shared.state.write().unwrap_or_else(|e| e.into_inner()) = State { registry, filter };

        let (poke_tx, poke_rx) = std::sync::mpsc::channel::<()>();
        let handler_shared = Arc::clone(&shared);
        let debounce = config.debounce.max(Duration::from_millis(10));
        let mut debouncer = notify_debouncer_full::new_debouncer(debounce, None, move |res: DebounceEventResult| {
            handle_batch(&handler_shared, res, &poke_tx);
        })
        .map_err(|e| WatchError::Notify(e.to_string()))?;

        let mut pending = Vec::new();
        for root in &roots {
            if root.is_dir() {
                debouncer
                    .watch(root, RecursiveMode::Recursive)
                    .map_err(|e| WatchError::Notify(format!("{}: {e}", root.display())))?;
            } else {
                pending.push(PendingRoot { root: root.clone(), watched_ancestor: None });
            }
        }
        let has_pending = !pending.is_empty();
        *shared.pending.lock().unwrap_or_else(|e| e.into_inner()) = pending;

        let debouncer: SharedDebouncer = Arc::new(Mutex::new(Some(debouncer)));
        if has_pending {
            let weak = Arc::downgrade(&debouncer);
            let helper_shared = Arc::clone(&shared);
            std::thread::Builder::new()
                .name("adv-watch-roots".into())
                .spawn(move || pending_roots_loop(helper_shared, weak, poke_rx))
                .map_err(|e| WatchError::Notify(format!("spawning helper thread: {e}")))?;
        }
        Ok(Self { shared, debouncer })
    }

    /// Replace the registry used for path -> solution mapping. **WP 1b.**
    ///
    /// Rebuilds the glob and `.gitignore` caches and re-seeds the content-hash cache by walking
    /// the solution dirs (synchronously, on the caller's thread). Invalid globs are reported as
    /// [`WatchEvent::Error`].
    pub fn set_registry(&self, registry: Registry) {
        let filter = self.shared.build_filter(&registry);
        let cache = ContentCache::seed(&filter);
        *self.shared.cache.lock().unwrap_or_else(|e| e.into_inner()) = cache;
        *self.shared.state.write().unwrap_or_else(|e| e.into_inner()) = State { registry, filter };
    }
}

impl Drop for Watcher {
    fn drop(&mut self) {
        let d = self.debouncer.lock().unwrap_or_else(|e| e.into_inner()).take();
        if let Some(d) = d {
            // Joins the debouncer thread, so no event is delivered after drop returns.
            d.stop();
        }
    }
}

/// Flatten a debounced event into `(path, kind)` pairs. Access and metadata-only events are
/// dropped.
fn flatten(ev: &DebouncedEvent) -> Vec<(&Path, ChangeKind)> {
    let exists_kind = |p: &Path, present: ChangeKind| {
        if p.exists() { present } else { ChangeKind::Removed }
    };
    match ev.kind {
        EventKind::Access(_) | EventKind::Modify(ModifyKind::Metadata(_)) => vec![],
        EventKind::Create(_) => ev.paths.iter().map(|p| (p.as_path(), ChangeKind::Created)).collect(),
        EventKind::Remove(_) => ev.paths.iter().map(|p| (p.as_path(), ChangeKind::Removed)).collect(),
        EventKind::Modify(ModifyKind::Name(mode)) => ev
            .paths
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let k = match mode {
                    RenameMode::From => ChangeKind::Removed,
                    RenameMode::To => ChangeKind::Created,
                    RenameMode::Both if i == 0 => ChangeKind::Removed,
                    RenameMode::Both => ChangeKind::Created,
                    _ => exists_kind(p, ChangeKind::Created),
                };
                (p.as_path(), k)
            })
            .collect(),
        EventKind::Modify(_) => ev.paths.iter().map(|p| (p.as_path(), ChangeKind::Modified)).collect(),
        EventKind::Any | EventKind::Other => {
            ev.paths.iter().map(|p| (p.as_path(), exists_kind(p, ChangeKind::Modified))).collect()
        }
    }
}

fn handle_batch(shared: &Shared, res: DebounceEventResult, poke: &std::sync::mpsc::Sender<()>) {
    let events = match res {
        Ok(events) => events,
        Err(errors) => {
            for e in errors {
                shared.send(WatchEvent::Error(e.to_string()));
            }
            return;
        }
    };

    let flat: Vec<(&Path, ChangeKind)> = events.iter().flat_map(flatten).collect();
    let mut manifests = events.iter().any(|e| e.need_rescan());
    let structural = flat.iter().any(|(_, k)| *k != ChangeKind::Modified);

    // A changed .gitignore must take effect for this very batch.
    if flat.iter().any(|(p, _)| p.file_name().is_some_and(|n| n == ".gitignore")) {
        let registry = shared.state.read().unwrap_or_else(|e| e.into_inner()).registry.clone();
        let filter = shared.build_filter(&registry);
        shared.state.write().unwrap_or_else(|e| e.into_inner()).filter = filter;
    }

    // Classify under the state lock; content checks happen afterwards, in event order.
    let mut ops: Vec<(&Path, Op)> = Vec::new();
    {
        let state = shared.state.read().unwrap_or_else(|e| e.into_inner());
        for (p, kind) in &flat {
            // A removed path that is a file again (atomic save: replace via rename) is judged by
            // its content, like a modify.
            let kind = if *kind == ChangeKind::Removed && p.is_file() { ChangeKind::Modified } else { *kind };
            let is_dir = kind != ChangeKind::Removed && p.is_dir();
            if kind == ChangeKind::Modified && is_dir {
                // A directory "modify" carries no content; its children report their own changes.
                continue;
            }
            let hit = state.filter.classify(p, kind, is_dir);
            let op = match (kind, is_dir, hit) {
                (ChangeKind::Removed, _, hit) => Op::Forget(hit),
                (_, true, Some(hit)) => Op::Count(hit),
                (_, false, Some(hit)) => Op::Check(hit),
                (_, _, None) => continue,
            };
            ops.push((p, op));
        }
    }

    let mut ids = BTreeSet::new();
    let mut count = |hit: Hit| match hit {
        Hit::Manifests => manifests = true,
        Hit::Solution(id) => {
            ids.insert(id);
        }
    };
    for (p, op) in ops {
        match op {
            Op::Forget(hit) => {
                shared.cache.lock().unwrap_or_else(|e| e.into_inner()).forget_tree(p);
                if let Some(hit) = hit {
                    count(hit);
                }
            }
            Op::Count(hit) => count(hit),
            Op::Check(hit) => {
                let h = cache::hash_file(p); // read outside the lock
                if shared.cache.lock().unwrap_or_else(|e| e.into_inner()).observe(p, h) {
                    count(hit);
                }
            }
        }
    }
    if manifests {
        shared.send(WatchEvent::ManifestsChanged);
    }
    if !ids.is_empty() {
        shared.send(WatchEvent::SolutionsChanged(ids.into_iter().collect()));
    }
    if structural && shared.has_pending() {
        let _ = poke.send(());
    }
}

/// What to do with one classified path.
enum Op {
    /// Removed: drop it (and anything below it) from the content cache; counts if it was a hit.
    Forget(Option<Hit>),
    /// A directory created: counts as is.
    Count(Hit),
    /// A file created or modified: counts only if its content hash changed.
    Check(Hit),
}

/// Runs on its own thread (never the notify thread): re-evaluates pending roots whenever a
/// structural change is seen, and once on start-up to close the start race.
fn pending_roots_loop(
    shared: Arc<Shared>,
    debouncer: Weak<Mutex<Option<Debouncer>>>,
    poke: std::sync::mpsc::Receiver<()>,
) {
    let mut first = true;
    while first || poke.recv().is_ok() {
        first = false;
        while poke.try_recv().is_ok() {}
        let Some(debouncer) = debouncer.upgrade() else {
            return;
        };
        let mut guard = debouncer.lock().unwrap_or_else(|e| e.into_inner());
        let Some(d) = guard.as_mut() else { return };
        let mut pending = shared.pending.lock().unwrap_or_else(|e| e.into_inner());
        let mut activated = false;
        let mut i = 0;
        while i < pending.len() {
            let root = pending[i].root.clone();
            if root.is_dir() {
                match d.watch(&root, RecursiveMode::Recursive) {
                    Ok(()) => {
                        let old = pending.remove(i).watched_ancestor;
                        unwatch_if_unused(d, old, &pending);
                        activated = true;
                        continue;
                    }
                    Err(e) => shared.send(WatchEvent::Error(format!("{}: {e}", root.display()))),
                }
            } else {
                let want = path::nearest_existing_ancestor(&root);
                if want != pending[i].watched_ancestor {
                    if let Some(a) = &want
                        && let Err(e) = d.watch(a, RecursiveMode::NonRecursive)
                    {
                        shared.send(WatchEvent::Error(format!(
                            "root {} does not exist and its parent {} cannot be watched: {e}",
                            root.display(),
                            a.display()
                        )));
                    }
                    let old = std::mem::replace(&mut pending[i].watched_ancestor, want);
                    unwatch_if_unused(d, old, &pending);
                }
            }
            i += 1;
        }
        drop(pending);
        drop(guard);
        if activated {
            shared.send(WatchEvent::ManifestsChanged);
        }
    }
}

fn unwatch_if_unused(d: &mut Debouncer, old: Option<PathBuf>, pending: &[PendingRoot]) {
    if let Some(old) = old
        && !pending.iter().any(|p| p.watched_ancestor.as_ref() == Some(&old))
    {
        let _ = d.unwatch(&old);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn watcher_is_send_and_sync() {
        fn assert<T: Send + Sync>() {}
        assert::<Watcher>();
    }
}
