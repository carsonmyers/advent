//! # adv-viz
//!
//! Renderer-agnostic visualization model. A run's protocol messages are fed into a [`Timeline`],
//! which maintains a [`Scene`] (all views' states + layout + watched values) per frame and lets
//! front ends scrub to any frame. View state types are produced by [`ViewKind`]s registered in a
//! [`KindRegistry`]; renderers (in `adv-viz-tui` / `adv-viz-egui`) downcast [`ViewState`] via
//! `as_any()` to the concrete types exported from [`primitives`].
//!
//! **Traits are contract (wave 0); `primitives`, `Scene` and `Timeline` bodies are WP 1e.**

use adv_protocol::{LayoutNode, Message};
use indexmap::IndexMap;
use serde_json::Value;
use std::any::Any;
use std::collections::BTreeMap;
use std::sync::Arc;

pub mod primitives;

#[derive(Debug, thiserror::Error, Clone, PartialEq)]
pub enum VizError {
    #[error("unknown view kind {0:?}")]
    UnknownKind(String),
    #[error("unknown view id {0:?}")]
    UnknownView(String),
    #[error("bad data for {kind}: {message}")]
    BadData { kind: String, message: String },
}

/// The mutable state of one view instance.
pub trait ViewState: Any + Send + Sync + dyn_clone::DynClone + std::fmt::Debug {
    fn kind(&self) -> &str;
    fn apply_snapshot(&mut self, data: &Value) -> Result<(), VizError>;
    fn apply_patch(&mut self, ops: &[Value]) -> Result<(), VizError>;
    fn as_any(&self) -> &dyn Any;
    /// Rough memory footprint, used by the timeline's memory cap.
    fn approx_bytes(&self) -> usize;
}
dyn_clone::clone_trait_object!(ViewState);

/// A factory for view states of one kind.
pub trait ViewKind: Send + Sync {
    fn name(&self) -> &'static str;
    fn init(&self, props: &Value) -> Result<Box<dyn ViewState>, VizError>;
}

/// Registry of view kinds. Cheap to clone.
#[derive(Clone, Default)]
pub struct KindRegistry {
    kinds: BTreeMap<String, Arc<dyn ViewKind>>,
}

impl KindRegistry {
    pub fn new() -> Self {
        Self::default()
    }
    /// Registry with every built-in primitive registered. **WP 1e.**
    pub fn builtin() -> Self {
        let mut r = Self::new();
        primitives::register_builtin(&mut r);
        r
    }
    pub fn register(&mut self, kind: Arc<dyn ViewKind>) {
        self.kinds.insert(kind.name().to_string(), kind);
    }
    pub fn get(&self, name: &str) -> Option<&Arc<dyn ViewKind>> {
        self.kinds.get(name)
    }
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.kinds.keys().map(|s| s.as_str())
    }
}

/// Declared metadata of a view.
#[derive(Debug, Clone, PartialEq)]
pub struct ViewMeta {
    pub id: String,
    pub kind: String,
    pub title: Option<String>,
    pub props: Value,
}

/// A view instance. `state` is `None` if the kind is unknown — renderers then show the raw
/// JSON in `fallback` (last snapshot, with patches appended).
#[derive(Debug, Clone)]
pub struct View {
    pub meta: ViewMeta,
    pub state: Option<Box<dyn ViewState>>,
    pub fallback: Value,
}

/// Everything visible at one point in time.
#[derive(Debug, Clone, Default)]
pub struct Scene {
    pub views: IndexMap<String, View>,
    pub layout: Option<LayoutNode>,
    pub values: IndexMap<String, Value>,
    pub progress: Option<(u64, Option<u64>, Option<String>)>,
}

impl Scene {
    /// Apply one message (view/snapshot/patch/layout/value/progress; others ignored).
    /// Errors are returned but the scene stays consistent. **WP 1e.**
    pub fn apply(&mut self, registry: &KindRegistry, msg: &Message) -> Result<(), VizError> {
        let _ = (registry, msg);
        todo!("WP 1e: Scene::apply")
    }
    /// Effective layout: explicit, else all views stacked vertically in declaration order.
    pub fn effective_layout(&self) -> LayoutNode {
        self.layout.clone().unwrap_or_else(|| LayoutNode::Split {
            split: adv_protocol::SplitDir::Vertical,
            children: self.views.keys().map(|k| LayoutNode::View { view: k.clone() }).collect(),
            weights: vec![],
        })
    }
}

#[derive(Debug, Clone)]
pub struct TimelineConfig {
    /// Store a full keyframe every N frames. Default 32.
    pub keyframe_every: usize,
    /// Approximate memory cap; when exceeded, keyframes/patch logs of old frames are thinned
    /// (old frames become unreachable individually; frame count stays). Default 512 MiB.
    pub max_bytes: usize,
}

impl Default for TimelineConfig {
    fn default() -> Self {
        Self { keyframe_every: 32, max_bytes: 512 * 1024 * 1024 }
    }
}

/// Frame-indexed history of a run's scene. Frame `i` is the scene state right after the `i`-th
/// `frame` message (frame 0 = after the first). Messages after the last `frame` belong to the
/// "live" pending frame returned by [`Timeline::live`].
pub struct Timeline {
    _private: (),
}

#[derive(Debug, Clone, PartialEq)]
pub struct FrameInfo {
    pub index: usize,
    pub label: Option<String>,
    /// Still reconstructible after thinning.
    pub available: bool,
}

impl Timeline {
    /// **WP 1e.**
    pub fn new(registry: KindRegistry, config: TimelineConfig) -> Self {
        let _ = (registry, config);
        todo!("WP 1e: Timeline::new")
    }
    /// Feed one message. **WP 1e.**
    pub fn push(&mut self, msg: &Message) {
        let _ = msg;
        todo!("WP 1e: Timeline::push")
    }
    /// Number of completed frames. **WP 1e.**
    pub fn len(&self) -> usize {
        todo!("WP 1e: Timeline::len")
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
    pub fn frames(&self) -> Vec<FrameInfo> {
        todo!("WP 1e: Timeline::frames")
    }
    /// The latest state including messages after the last frame. **WP 1e.**
    pub fn live(&self) -> &Scene {
        todo!("WP 1e: Timeline::live")
    }
    /// Reconstruct frame `index` (nearest keyframe + replay). `None` if out of range or thinned.
    /// **WP 1e.**
    pub fn scene_at(&self, index: usize) -> Option<Scene> {
        let _ = index;
        todo!("WP 1e: Timeline::scene_at")
    }
    /// Errors encountered while applying messages (view id, message), most recent last.
    pub fn errors(&self) -> &[(String, VizError)] {
        todo!("WP 1e: Timeline::errors")
    }
}
