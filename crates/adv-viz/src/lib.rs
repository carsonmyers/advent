//! # adv-viz
//!
//! Renderer-agnostic visualization model. A run's protocol messages are fed into a [`Timeline`],
//! which maintains a [`Scene`] (all views' states + layout + watched values) per frame and lets
//! front ends scrub to any frame. View state types are produced by [`ViewKind`]s registered in a
//! [`KindRegistry`]; renderers (in `adv-viz-tui` / `adv-viz-egui`) downcast [`ViewState`] via
//! `as_any()` to the concrete types exported from [`primitives`].
//!
//! See `GUIDE.md` in this crate for the state representations and how to add a custom kind.

use adv_protocol::{LayoutNode, Message};
use indexmap::IndexMap;
use serde_json::Value;
use std::any::Any;
use std::collections::{BTreeMap, VecDeque};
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

/// Maximum number of patch ops kept in an unknown-kind view's `fallback["patches"]`.
pub const MAX_FALLBACK_PATCHES: usize = 1000;
/// Maximum number of errors kept by a [`Timeline`] (later ones are only counted).
pub const MAX_ERRORS: usize = 1000;

impl Scene {
    /// Apply one message (view/snapshot/patch/layout/value/progress; others ignored).
    /// Errors are returned but the scene stays consistent.
    ///
    /// * `view` (re)declares a view, resetting its state (its position in `views` is kept on
    ///   re-declaration). Unknown kinds get `state: None`; if the kind's `init` fails the view is
    ///   still declared with `state: None` and the error is returned.
    /// * `snapshot`/`patch` on an undeclared id → [`VizError::UnknownView`]. For a view without
    ///   state, a snapshot replaces `fallback` and patch ops are appended to
    ///   `fallback["patches"]` (capped at [`MAX_FALLBACK_PATCHES`], with a `patches_dropped`
    ///   count; a non-object fallback is wrapped as `{"data": <old>}` first).
    pub fn apply(&mut self, registry: &KindRegistry, msg: &Message) -> Result<(), VizError> {
        match msg {
            Message::View { id, kind, title, props } => {
                let (state, err) = match registry.get(kind) {
                    Some(k) => match k.init(props) {
                        Ok(s) => (Some(s), None),
                        Err(e) => (None, Some(e)),
                    },
                    None => (None, None),
                };
                let meta = ViewMeta { id: id.clone(), kind: kind.clone(), title: title.clone(), props: props.clone() };
                self.views.insert(id.clone(), View { meta, state, fallback: Value::Null });
                err.map_or(Ok(()), Err)
            }
            Message::Snapshot { id, data } => {
                let view = self.views.get_mut(id).ok_or_else(|| VizError::UnknownView(id.clone()))?;
                match &mut view.state {
                    Some(s) => s.apply_snapshot(data),
                    None => {
                        view.fallback = data.clone();
                        Ok(())
                    }
                }
            }
            Message::Patch { id, ops } => {
                let view = self.views.get_mut(id).ok_or_else(|| VizError::UnknownView(id.clone()))?;
                match &mut view.state {
                    Some(s) => s.apply_patch(ops),
                    None => {
                        append_fallback_patches(&mut view.fallback, ops);
                        Ok(())
                    }
                }
            }
            Message::Layout { root } => {
                self.layout = Some(root.clone());
                Ok(())
            }
            Message::Value { name, value } => {
                self.values.insert(name.clone(), value.clone());
                Ok(())
            }
            Message::Progress { done, total, label } => {
                self.progress = Some((*done, *total, label.clone()));
                Ok(())
            }
            _ => Ok(()),
        }
    }
    /// Effective layout: explicit, else all views stacked vertically in declaration order.
    pub fn effective_layout(&self) -> LayoutNode {
        self.layout.clone().unwrap_or_else(|| LayoutNode::Split {
            split: adv_protocol::SplitDir::Vertical,
            children: self.views.keys().map(|k| LayoutNode::View { view: k.clone() }).collect(),
            weights: vec![],
        })
    }
    pub fn view(&self, id: &str) -> Option<&View> {
        self.views.get(id)
    }
    /// The state of view `id`, if declared with a known kind.
    pub fn state(&self, id: &str) -> Option<&dyn ViewState> {
        self.views.get(id)?.state.as_deref()
    }
    /// The state of view `id` downcast to a concrete type, e.g. `scene.state_as::<GridState>("map")`.
    pub fn state_as<T: 'static>(&self, id: &str) -> Option<&T> {
        self.state(id)?.as_any().downcast_ref::<T>()
    }
    /// Rough memory footprint (used for timeline keyframes).
    pub fn approx_bytes(&self) -> usize {
        let views: usize = self
            .views
            .values()
            .map(|v| {
                128 + v.meta.id.len() * 2
                    + v.meta.kind.len()
                    + primitives::value_bytes(&v.meta.props)
                    + v.state.as_ref().map_or(0, |s| s.approx_bytes())
                    + if v.fallback.is_null() { 0 } else { primitives::value_bytes(&v.fallback) }
            })
            .sum();
        let values: usize = self.values.iter().map(|(k, v)| 32 + k.len() + primitives::value_bytes(v)).sum();
        128 + views + values
    }
    /// Deterministic JSON dump of the whole scene (states via [`primitives::state_to_json`];
    /// custom states as their `Debug` string). Used for tests and debugging.
    pub fn to_json(&self) -> Value {
        let views: Vec<Value> = self
            .views
            .values()
            .map(|v| {
                let state = match &v.state {
                    None => Value::Null,
                    Some(s) => {
                        primitives::state_to_json(s.as_ref()).unwrap_or_else(|| Value::String(format!("{s:?}")))
                    }
                };
                serde_json::json!({
                    "id": v.meta.id, "kind": v.meta.kind, "title": v.meta.title, "props": v.meta.props,
                    "state": state, "fallback": v.fallback,
                })
            })
            .collect();
        serde_json::json!({
            "views": views,
            "layout": self.layout.as_ref().map(|l| serde_json::to_value(l).unwrap_or(Value::Null)),
            "values": self.values,
            "progress": self.progress,
        })
    }
}

fn append_fallback_patches(fallback: &mut Value, ops: &[Value]) {
    if !fallback.is_object() {
        let old = std::mem::take(fallback);
        *fallback = if old.is_null() { serde_json::json!({}) } else { serde_json::json!({ "data": old }) };
    }
    let obj = fallback.as_object_mut().expect("object");
    let arr = obj.entry("patches").or_insert_with(|| Value::Array(vec![]));
    if !arr.is_array() {
        *arr = Value::Array(vec![]);
    }
    let arr = arr.as_array_mut().expect("array");
    arr.extend(ops.iter().cloned());
    let excess = arr.len().saturating_sub(MAX_FALLBACK_PATCHES);
    if excess > 0 {
        arr.drain(..excess);
        let dropped = obj.get("patches_dropped").and_then(Value::as_u64).unwrap_or(0) + excess as u64;
        obj.insert("patches_dropped".into(), dropped.into());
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

/// A run of frames sharing one keyframe.
struct Segment {
    /// Frame index whose scene `keyframe` is.
    first_frame: usize,
    keyframe: Scene,
    keyframe_bytes: usize,
    /// Scene-affecting messages after `first_frame`, encoded as compact JSON (much smaller than
    /// `Message` values; decoded on replay).
    log: Vec<Box<str>>,
    log_bytes: usize,
    /// `frame_ends[j]` = `log.len()` at frame `first_frame + 1 + j`.
    frame_ends: Vec<usize>,
}

impl Segment {
    fn frame_count(&self) -> usize {
        1 + self.frame_ends.len()
    }
    fn bytes(&self) -> usize {
        self.keyframe_bytes + self.log_bytes + self.frame_ends.len() * 8
    }
    /// Log prefix to replay on top of the keyframe for `frame`.
    fn log_end(&self, frame: usize) -> usize {
        if frame == self.first_frame { 0 } else { self.frame_ends[frame - self.first_frame - 1] }
    }
}

/// Frame-indexed history of a run's scene. Frame `i` is the scene state right after the `i`-th
/// `frame` message (frame 0 = after the first). Messages after the last `frame` belong to the
/// "live" pending frame returned by [`Timeline::live`].
///
/// Storage: frames are grouped into segments, each holding a full [`Scene`] keyframe (the scene
/// at the segment's first frame) plus the encoded scene-affecting messages up to the next
/// keyframe. A new segment starts every `keyframe_every` frames, or earlier once the current
/// segment's log exceeds `max_bytes / 16` (bounding replay cost for very chatty frames).
/// [`scene_at`](Self::scene_at) clones the keyframe and replays at most one segment's log.
/// When the tracked size (keyframes + logs) exceeds `max_bytes`, the oldest segments are dropped
/// (never the newest); their frames report `available: false`.
pub struct Timeline {
    registry: KindRegistry,
    config: TimelineConfig,
    live: Scene,
    labels: Vec<Option<String>>,
    segments: VecDeque<Segment>,
    first_available: usize,
    bytes: usize,
    errors: Vec<(String, VizError)>,
    errors_dropped: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FrameInfo {
    pub index: usize,
    pub label: Option<String>,
    /// Still reconstructible after thinning.
    pub available: bool,
}

fn affects_scene(msg: &Message) -> bool {
    matches!(
        msg,
        Message::View { .. }
            | Message::Snapshot { .. }
            | Message::Patch { .. }
            | Message::Layout { .. }
            | Message::Value { .. }
            | Message::Progress { .. }
    )
}

fn msg_view_id(msg: &Message) -> String {
    match msg {
        Message::View { id, .. } | Message::Snapshot { id, .. } | Message::Patch { id, .. } => id.clone(),
        _ => String::new(),
    }
}

impl Timeline {
    pub fn new(registry: KindRegistry, config: TimelineConfig) -> Self {
        let config = TimelineConfig { keyframe_every: config.keyframe_every.max(1), ..config };
        Self {
            registry,
            config,
            live: Scene::default(),
            labels: Vec::new(),
            segments: VecDeque::new(),
            first_available: 0,
            bytes: 0,
            errors: Vec::new(),
            errors_dropped: 0,
        }
    }
    /// Timeline with the built-in kinds and the default config.
    pub fn with_builtins() -> Self {
        Self::new(KindRegistry::builtin(), TimelineConfig::default())
    }
    pub fn registry(&self) -> &KindRegistry {
        &self.registry
    }
    pub fn config(&self) -> &TimelineConfig {
        &self.config
    }

    /// Feed one message.
    pub fn push(&mut self, msg: &Message) {
        match msg {
            Message::Frame { label } => {
                let index = self.labels.len();
                self.labels.push(label.clone());
                let start_new = self.segments.back().is_none_or(|s| {
                    s.frame_count() >= self.config.keyframe_every || s.log_bytes >= self.config.max_bytes / 16
                });
                if start_new {
                    let keyframe = self.live.clone();
                    let keyframe_bytes = keyframe.approx_bytes();
                    self.bytes += keyframe_bytes;
                    self.segments.push_back(Segment {
                        first_frame: index,
                        keyframe,
                        keyframe_bytes,
                        log: Vec::new(),
                        log_bytes: 0,
                        frame_ends: Vec::new(),
                    });
                } else {
                    let seg = self.segments.back_mut().expect("segment");
                    seg.frame_ends.push(seg.log.len());
                    self.bytes += 8;
                }
                self.thin();
            }
            m if affects_scene(m) => {
                if let Err(e) = self.live.apply(&self.registry, m) {
                    if self.errors.len() < MAX_ERRORS {
                        self.errors.push((msg_view_id(m), e));
                    } else {
                        self.errors_dropped += 1;
                    }
                }
                // Before the first frame there is no segment: frame 0's keyframe captures it all.
                if let Some(seg) = self.segments.back_mut() {
                    let enc = adv_protocol::encode(m).into_boxed_str();
                    let b = enc.len() + 16;
                    seg.log_bytes += b;
                    seg.log.push(enc);
                    self.bytes += b;
                    self.thin();
                }
            }
            _ => {}
        }
    }

    fn thin(&mut self) {
        while self.bytes > self.config.max_bytes && self.segments.len() > 1 {
            let s = self.segments.pop_front().expect("segment");
            self.bytes = self.bytes.saturating_sub(s.bytes());
            self.first_available = self.segments.front().map_or(self.labels.len(), |s| s.first_frame);
        }
    }

    /// Number of completed frames.
    pub fn len(&self) -> usize {
        self.labels.len()
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
    pub fn frames(&self) -> Vec<FrameInfo> {
        self.labels
            .iter()
            .enumerate()
            .map(|(index, label)| FrameInfo { index, label: label.clone(), available: index >= self.first_available })
            .collect()
    }
    /// Label of frame `index` (`None` if unlabelled or out of range).
    pub fn frame_label(&self, index: usize) -> Option<&str> {
        self.labels.get(index)?.as_deref()
    }
    /// Whether frame `index` exists and has not been thinned away.
    pub fn is_available(&self, index: usize) -> bool {
        index < self.labels.len() && index >= self.first_available
    }
    /// The oldest frame still reconstructible (`len()` if there are none).
    pub fn first_available(&self) -> usize {
        self.first_available
    }
    /// Tracked memory (keyframes + message logs), compared against `max_bytes`.
    pub fn approx_bytes(&self) -> usize {
        self.bytes
    }
    /// Number of stored keyframes.
    pub fn keyframe_count(&self) -> usize {
        self.segments.len()
    }
    /// The latest state including messages after the last frame.
    pub fn live(&self) -> &Scene {
        &self.live
    }

    fn segment_for(&self, index: usize) -> Option<&Segment> {
        if !self.is_available(index) {
            return None;
        }
        let pos = self.segments.partition_point(|s| s.first_frame <= index);
        let seg = self.segments.get(pos.checked_sub(1)?)?;
        (index < seg.first_frame + seg.frame_count()).then_some(seg)
    }

    fn decoded(seg: &Segment, end: usize) -> impl Iterator<Item = Message> + '_ {
        seg.log[..end].iter().filter_map(|s| serde_json::from_str::<Message>(s).ok())
    }

    /// Reconstruct frame `index` (nearest keyframe + replay). `None` if out of range or thinned.
    pub fn scene_at(&self, index: usize) -> Option<Scene> {
        let seg = self.segment_for(index)?;
        let mut scene = seg.keyframe.clone();
        for m in Self::decoded(seg, seg.log_end(index)) {
            let _ = scene.apply(&self.registry, &m);
        }
        Some(scene)
    }

    /// Watched values at frame `index` without rebuilding view states (cheaper than
    /// `scene_at(i).values`). `None` if out of range or thinned.
    pub fn values_at(&self, index: usize) -> Option<IndexMap<String, Value>> {
        let seg = self.segment_for(index)?;
        let mut values = seg.keyframe.values.clone();
        for m in Self::decoded(seg, seg.log_end(index)) {
            if let Message::Value { name, value } = m {
                values.insert(name, value);
            }
        }
        Some(values)
    }

    /// Errors encountered while applying messages (view id, message), most recent last.
    /// Capped at [`MAX_ERRORS`] (the earliest are kept); see [`errors_dropped`](Self::errors_dropped).
    pub fn errors(&self) -> &[(String, VizError)] {
        &self.errors
    }
    /// Number of errors not kept because of the cap.
    pub fn errors_dropped(&self) -> usize {
        self.errors_dropped
    }
}

