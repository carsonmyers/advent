//! Scene apply rules, unknown-kind fallback, timeline replay consistency, thinning, performance.

use adv_protocol::{LayoutNode, Message, SplitDir};
use adv_viz::primitives::{ArrayState, GridState};
use adv_viz::{KindRegistry, MAX_FALLBACK_PATCHES, Scene, Timeline, TimelineConfig, VizError};
use serde_json::{Value, json};

fn view(id: &str, kind: &str, props: Value) -> Message {
    Message::View { id: id.into(), kind: kind.into(), title: Some(id.to_uppercase()), props }
}
fn snap(id: &str, data: Value) -> Message {
    Message::Snapshot { id: id.into(), data }
}
fn patch(id: &str, ops: Value) -> Message {
    Message::Patch { id: id.into(), ops: ops.as_array().unwrap().clone() }
}
fn frame(label: &str) -> Message {
    Message::Frame { label: Some(label.into()) }
}

// ------------------------------------------------------------------ Scene

#[test]
fn scene_apply_rules() {
    let r = KindRegistry::builtin();
    let mut s = Scene::default();
    s.apply(&r, &view("g", "grid", json!({"palette": {"#": "bad"}}))).unwrap();
    s.apply(&r, &snap("g", json!({"rows": ["#."]}))).unwrap();
    s.apply(&r, &patch("g", json!([{"op":"set","x":1,"y":0,"v":"#"}]))).unwrap();
    assert_eq!(s.state_as::<GridState>("g").unwrap().to_rows(), vec!["##"]);
    assert_eq!(s.view("g").unwrap().meta.title.as_deref(), Some("G"));
    assert!(s.state_as::<ArrayState>("g").is_none());

    assert_eq!(s.apply(&r, &snap("nope", json!({}))), Err(VizError::UnknownView("nope".into())));
    assert_eq!(s.apply(&r, &patch("nope", json!([]))), Err(VizError::UnknownView("nope".into())));
    assert!(matches!(s.apply(&r, &snap("g", json!({}))), Err(VizError::BadData { .. })));
    assert_eq!(s.state_as::<GridState>("g").unwrap().to_rows(), vec!["##"]);

    // layout / value / progress
    s.apply(&r, &view("a", "array", Value::Null)).unwrap();
    let def = s.effective_layout();
    assert!(matches!(&def, LayoutNode::Split { children, .. } if children.len() == 2));
    let lay = LayoutNode::Split {
        split: SplitDir::Horizontal,
        children: vec![LayoutNode::View { view: "a".into() }, LayoutNode::View { view: "g".into() }],
        weights: vec![1.0, 2.0],
    };
    s.apply(&r, &Message::Layout { root: lay.clone() }).unwrap();
    assert_eq!(s.effective_layout(), lay);
    s.apply(&r, &Message::Value { name: "x".into(), value: json!(1) }).unwrap();
    s.apply(&r, &Message::Value { name: "x".into(), value: json!(2) }).unwrap();
    assert_eq!(s.values["x"], json!(2));
    s.apply(&r, &Message::Progress { done: 3, total: Some(10), label: Some("p".into()) }).unwrap();
    assert_eq!(s.progress, Some((3, Some(10), Some("p".into()))));

    // ignored messages
    for m in [Message::log("hi"), Message::answer(1), Message::frame(None), Message::Error { msg: "e".into() }] {
        s.apply(&r, &m).unwrap();
    }

    // re-declaring resets state and keeps position
    s.apply(&r, &view("g", "grid", Value::Null)).unwrap();
    assert_eq!(s.state_as::<GridState>("g").unwrap().width(), 0);
    assert_eq!(s.views.keys().collect::<Vec<_>>(), vec!["g", "a"]);
    // re-declaring with a different kind
    s.apply(&r, &view("g", "array", Value::Null)).unwrap();
    assert!(s.state_as::<ArrayState>("g").is_some());
}

#[test]
fn scene_init_error_declares_stateless_view() {
    let r = KindRegistry::builtin();
    let mut s = Scene::default();
    assert!(matches!(s.apply(&r, &view("m", "memory", json!({"radix": 3}))), Err(VizError::BadData { .. })));
    assert!(s.view("m").unwrap().state.is_none());
    s.apply(&r, &snap("m", json!({"cells": [1]}))).unwrap();
    assert_eq!(s.view("m").unwrap().fallback, json!({"cells": [1]}));
}

#[test]
fn unknown_kind_fallback() {
    let r = KindRegistry::builtin();
    let mut s = Scene::default();
    s.apply(&r, &view("x", "asm", json!({"a": 1}))).unwrap();
    let v = s.view("x").unwrap();
    assert!(v.state.is_none());
    assert_eq!(v.fallback, Value::Null);

    s.apply(&r, &patch("x", json!([{"op":"a"}]))).unwrap();
    assert_eq!(s.view("x").unwrap().fallback, json!({"patches": [{"op":"a"}]}));

    s.apply(&r, &snap("x", json!({"pc": 3}))).unwrap();
    assert_eq!(s.view("x").unwrap().fallback, json!({"pc": 3}));
    s.apply(&r, &patch("x", json!([{"op":"b"}, {"op":"c"}]))).unwrap();
    assert_eq!(s.view("x").unwrap().fallback, json!({"pc": 3, "patches": [{"op":"b"}, {"op":"c"}]}));

    s.apply(&r, &snap("x", json!([1, 2]))).unwrap();
    s.apply(&r, &patch("x", json!([{"op":"d"}]))).unwrap();
    assert_eq!(s.view("x").unwrap().fallback, json!({"data": [1, 2], "patches": [{"op":"d"}]}));

    // cap
    let ops: Vec<Value> = (0..MAX_FALLBACK_PATCHES + 10).map(|i| json!({"op": "n", "i": i})).collect();
    s.apply(&r, &Message::Patch { id: "x".into(), ops }).unwrap();
    let fb = &s.view("x").unwrap().fallback;
    let arr = fb["patches"].as_array().unwrap();
    assert_eq!(arr.len(), MAX_FALLBACK_PATCHES);
    assert_eq!(fb["patches_dropped"], json!(11));
    assert_eq!(arr.last().unwrap()["i"], json!(MAX_FALLBACK_PATCHES + 9));

    // to_json works with stateless views
    assert_eq!(s.to_json()["views"][0]["state"], Value::Null);
}

// ------------------------------------------------------------------ Timeline basics

#[test]
fn timeline_basics() {
    let mut t = Timeline::new(KindRegistry::builtin(), TimelineConfig { keyframe_every: 2, ..Default::default() });
    assert!(t.is_empty());
    assert!(t.scene_at(0).is_none());
    t.push(&view("a", "array", Value::Null));
    t.push(&snap("a", json!({"items": [0]})));
    t.push(&frame("f0"));
    for i in 1..5 {
        t.push(&patch("a", json!([{"op":"push","v":i}])));
        t.push(&Message::Value { name: "i".into(), value: json!(i) });
        t.push(&Message::log("ignored"));
        t.push(&Message::Frame { label: if i == 2 { None } else { Some(format!("f{i}")) } });
    }
    t.push(&patch("a", json!([{"op":"push","v":99}])));
    t.push(&patch("zz", json!([])));
    assert_eq!(t.len(), 5);
    assert_eq!(t.frame_label(0), Some("f0"));
    assert_eq!(t.frame_label(2), None);
    assert_eq!(t.frame_label(9), None);
    assert_eq!(t.keyframe_count(), 3);
    for i in 0..5 {
        let s = t.scene_at(i).unwrap();
        assert_eq!(s.state_as::<ArrayState>("a").unwrap().len(), i + 1, "frame {i}");
        let vals = t.values_at(i).unwrap();
        assert_eq!(vals.get("i").cloned(), if i == 0 { None } else { Some(json!(i)) });
    }
    assert!(t.scene_at(5).is_none());
    assert_eq!(t.live().state_as::<ArrayState>("a").unwrap().len(), 6);
    assert_eq!(t.errors().len(), 1);
    assert_eq!(t.errors()[0], ("zz".to_string(), VizError::UnknownView("zz".into())));
    let f = t.frames();
    assert_eq!(f.len(), 5);
    assert!(f.iter().all(|f| f.available));
    assert_eq!(f[3].label.as_deref(), Some("f3"));
    assert!(t.approx_bytes() > 0);
}

#[test]
fn timeline_errors_capped() {
    let mut t = Timeline::with_builtins();
    for _ in 0..1200 {
        t.push(&snap("missing", json!({})));
    }
    assert_eq!(t.errors().len(), adv_viz::MAX_ERRORS);
    assert_eq!(t.errors_dropped(), 200);
}

// ------------------------------------------------------------------ property-style consistency

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
    fn i(&mut self, n: i64) -> i64 {
        self.below(n as u64) as i64
    }
}

fn random_message(r: &mut Rng) -> Message {
    const VALS: [&str; 4] = ["#", ".", "@", "12"];
    let styles = ["current", "visited", "path"];
    match r.below(30) {
        0 => view("g", "grid", json!({"palette": {"#": "dim"}})),
        1 => snap("g", json!({"rows": ["#....", ".#...", "..#.."]})),
        2..=9 => {
            let ops = (0..1 + r.below(3))
                .map(|_| match r.below(8) {
                    0..=2 => json!({"op":"set","x":r.i(7) - 1,"y":r.i(4),"v":(VALS[r.below(4) as usize])}),
                    3 => json!({"op":"highlight","cells":[[r.i(5), r.i(3)]],"style":styles[r.below(3) as usize]}),
                    4 => json!({"op":"clear_highlight","style":styles[r.below(3) as usize]}),
                    5 => json!({"op":"marker","x":r.i(5),"y":r.i(3),"label":"^"}),
                    6 => json!({"op":"resize","width":3 + r.below(4),"height":2 + r.below(3),"fill":"."}),
                    _ => json!({"op":"set_many","cells":[[r.i(5), r.i(3), "x"], [r.i(5), r.i(3), "yy"]]}),
                })
                .collect::<Vec<_>>();
            Message::Patch { id: "g".into(), ops }
        }
        10 => view("a", "array", Value::Null),
        11..=14 => {
            let op = match r.below(6) {
                0 => json!({"op":"push","v":r.below(100)}),
                1 => json!({"op":"pop"}),
                2 => json!({"op":"swap","i":r.below(4),"j":r.below(4)}),
                3 => json!({"op":"pointer","name":"p","i":r.below(5)}),
                4 => json!({"op":"highlight","indices":[r.below(5)],"style":"good"}),
                _ => json!({"op":"remove","i":r.below(4)}),
            };
            patch("a", json!([op]))
        }
        15 => view("t", "tree", Value::Null),
        16..=17 => {
            let id = format!("n{}", r.below(8));
            let op = match r.below(3) {
                0 => json!({"op":"add_node","id":id,"label":"L"}),
                1 => json!({"op":"add_node","id":id,"label":"C","parent":format!("n{}", r.below(8))}),
                _ => json!({"op":"remove","id":id}),
            };
            patch("t", json!([op]))
        }
        18 => view("x", "custom-thing", Value::Null),
        19 => patch("x", json!([{"op":"anything","n":r.below(10)}])),
        20 => snap("x", json!({"v": r.below(10)})),
        21..=23 => Message::Value { name: format!("v{}", r.below(3)), value: json!(r.below(1000)) },
        24 => Message::Progress { done: r.below(100), total: Some(100), label: None },
        25 => Message::Layout { root: LayoutNode::View { view: "g".into() } },
        26 => Message::log("noise"),
        27 => view("s", "series", Value::Null),
        28 => patch("s", json!([{"op":"push","name":"y","v":r.below(50) as f64 / 2.0}])),
        _ => snap("m", json!({"cells": [1]})), // m is never declared: UnknownView
    }
}

fn check_consistency(seed: u64, config: TimelineConfig) {
    let reg = KindRegistry::builtin();
    let mut rng = Rng(seed);
    let mut t = Timeline::new(reg.clone(), config);
    let mut direct = Scene::default();
    let mut expected: Vec<Value> = Vec::new();
    for _ in 0..6000 {
        let msg = if rng.below(8) == 0 { frame("f") } else { random_message(&mut rng) };
        t.push(&msg);
        let _ = direct.apply(&reg, &msg);
        if matches!(msg, Message::Frame { .. }) {
            expected.push(direct.to_json());
        }
    }
    assert!(expected.len() > 500);
    assert_eq!(t.len(), expected.len());
    for (i, want) in expected.iter().enumerate() {
        let got = t.scene_at(i).unwrap_or_else(|| panic!("frame {i} unavailable"));
        assert_eq!(&got.to_json(), want, "frame {i}");
        assert_eq!(&t.values_at(i).unwrap(), &got.values);
    }
    assert_eq!(t.live().to_json(), direct.to_json());
    assert!(!t.errors().is_empty());
}

#[test]
fn scene_at_matches_direct_application() {
    for seed in [1, 42, 0xdead_beef] {
        check_consistency(seed, TimelineConfig { keyframe_every: 7, ..Default::default() });
    }
    check_consistency(7, TimelineConfig { keyframe_every: 1, ..Default::default() });
    check_consistency(9, TimelineConfig { keyframe_every: 64, max_bytes: usize::MAX / 2 });
    // adaptive keyframing (max_bytes / 16 log threshold) without thinning
    check_consistency(11, TimelineConfig { keyframe_every: 1000, max_bytes: 1024 * 1024 });
}

#[test]
fn adaptive_keyframes_when_log_is_large() {
    let mut t = Timeline::new(KindRegistry::builtin(), TimelineConfig { keyframe_every: 1000, max_bytes: 512 * 1024 });
    t.push(&view("a", "array", Value::Null));
    t.push(&snap("a", json!({"items": [0]})));
    for i in 0..200 {
        for _ in 0..20 {
            t.push(&patch("a", json!([{"op":"set","i":0,"v":i}])));
        }
        t.push(&frame("f"));
    }
    // ~200 KB of log with a 32 KiB per-segment log budget: several keyframes, nothing thinned.
    assert!(t.keyframe_count() > 4, "{}", t.keyframe_count());
    assert_eq!(t.first_available(), 0);
    let s = t.scene_at(150).unwrap();
    assert_eq!(s.state_as::<ArrayState>("a").unwrap().get(0), Some(&json!(150)));
}

// ------------------------------------------------------------------ thinning

#[test]
fn thinning_drops_oldest_frames() {
    let max_bytes = 20_000;
    let mut t = Timeline::new(KindRegistry::builtin(), TimelineConfig { keyframe_every: 4, max_bytes });
    let reg = KindRegistry::builtin();
    let mut direct = Scene::default();
    let mut expected = Vec::new();
    let push = |t: &mut Timeline, d: &mut Scene, m: Message| {
        t.push(&m);
        let _ = d.apply(&reg, &m);
    };
    push(&mut t, &mut direct, view("g", "grid", Value::Null));
    push(&mut t, &mut direct, snap("g", json!({"rows": ["..........", ".........."]})));
    for i in 0..400i64 {
        push(&mut t, &mut direct, patch("g", json!([{"op":"set","x":i % 10,"y":i % 2,"v":(i % 7).to_string()}])));
        push(&mut t, &mut direct, Message::Value { name: "i".into(), value: json!(i) });
        push(&mut t, &mut direct, frame(&format!("step {i}")));
        expected.push(direct.to_json());
        assert!(t.approx_bytes() <= max_bytes || t.keyframe_count() == 1, "bytes {}", t.approx_bytes());
    }
    assert_eq!(t.len(), 400, "frame count stays");
    let first = t.first_available();
    assert!(first > 0 && first < 400, "first available {first}");
    let frames = t.frames();
    assert_eq!(frames.len(), 400);
    for f in &frames {
        assert_eq!(f.available, f.index >= first);
        assert_eq!(f.label.as_deref(), Some(format!("step {}", f.index).as_str()));
        assert_eq!(t.is_available(f.index), f.available);
        match t.scene_at(f.index) {
            None => assert!(!f.available),
            Some(s) => assert_eq!(s.to_json(), expected[f.index]),
        }
    }
    assert!(t.scene_at(0).is_none());
    assert!(t.values_at(0).is_none());
    assert!(t.scene_at(399).is_some());
    assert_eq!(t.live().to_json(), direct.to_json());
}

#[test]
fn thinning_with_tiny_cap_keeps_latest_segment() {
    let mut t = Timeline::new(KindRegistry::builtin(), TimelineConfig { keyframe_every: 3, max_bytes: 1 });
    t.push(&view("a", "array", Value::Null));
    for i in 0..50 {
        t.push(&patch("a", json!([{"op":"push","v":i}])));
        t.push(&frame("f"));
    }
    assert_eq!(t.len(), 50);
    assert_eq!(t.keyframe_count(), 1);
    assert_eq!(t.first_available(), 49);
    assert!(t.scene_at(48).is_none());
    assert_eq!(t.scene_at(49).unwrap().state_as::<ArrayState>("a").unwrap().len(), 50);
}

// ------------------------------------------------------------------ performance

/// `cargo test -p adv-viz --release --test timeline -- --ignored --nocapture`
#[test]
#[ignore]
fn perf_million_grid_patches() {
    let mut msgs = Vec::with_capacity(1_010_000);
    msgs.push(view("g", "grid", Value::Null));
    msgs.push(snap("g", json!({"rows": vec![".".repeat(200); 200]})));
    let mut rng = Rng(12345);
    for i in 0..1_000_000u64 {
        let (x, y) = (rng.below(200), rng.below(200));
        msgs.push(patch("g", json!([{"op":"set","x":x,"y":y,"v":if i % 2 == 0 { "#" } else { "." }}])));
        if i % 100 == 99 {
            msgs.push(frame("f"));
        }
    }
    let mut t = Timeline::with_builtins();
    let start = std::time::Instant::now();
    for m in &msgs {
        t.push(m);
    }
    let push = start.elapsed();
    assert_eq!(t.len(), 10_000);
    assert!(t.errors().is_empty());

    let start = std::time::Instant::now();
    let n = 200;
    for _ in 0..n {
        let i = rng.below(10_000) as usize;
        assert!(t.scene_at(i).is_some());
    }
    let scrub = start.elapsed() / n;
    eprintln!(
        "push 1M patches: {push:?}; scene_at avg: {scrub:?}; tracked bytes: {} MiB; keyframes: {}",
        t.approx_bytes() / (1024 * 1024),
        t.keyframe_count()
    );
    assert!(push.as_secs_f64() < 2.0, "push took {push:?}");
}
