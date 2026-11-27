//! Headless egui rendering tests: every kind renders, layouts split space, interaction updates
//! zoom/pan, hover shows a tooltip, big grids use the texture path.

use adv_protocol::Message;
use adv_viz::{KindRegistry, Scene};
use adv_viz_egui::{EguiCtx, EguiRegistry, EguiRenderer, GridRenderer};
use egui::epaint::{ClippedShape, Shape};
use egui::{Context, Event, FullOutput, Pos2, RawInput, Rect, pos2, vec2};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Instant;

fn scene(msgs: &[Value]) -> Scene {
    let reg = KindRegistry::builtin();
    let mut s = Scene::default();
    for m in msgs {
        let msg: Message = serde_json::from_value(m.clone()).unwrap();
        s.apply(&reg, &msg).unwrap();
    }
    s
}

fn input(events: Vec<Event>) -> RawInput {
    RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 800.0))),
        max_texture_side: Some(4096),
        events,
        ..Default::default()
    }
}

/// The parts of a [`FullOutput`] the tests inspect (texture deltas are consumed here, since
/// epaint panics when unapplied deltas are dropped).
struct Out {
    shapes: Vec<ClippedShape>,
    /// Number of texture uploads/updates this frame.
    uploads: usize,
}

fn finish(mut out: FullOutput) -> Out {
    let uploads = out.textures_delta.set.len();
    out.textures_delta.clear();
    Out { shapes: std::mem::take(&mut out.shapes), uploads }
}

fn frame(ctx: &Context, events: Vec<Event>, f: &mut dyn FnMut(&mut egui::Ui)) -> Out {
    finish(ctx.run_ui(input(events), |ui| {
        egui::CentralPanel::default().show(ui, |ui| f(ui));
    }))
}

fn collect_text(shape: &Shape, out: &mut Vec<String>) {
    match shape {
        Shape::Text(t) => out.push(t.galley.text().to_string()),
        Shape::Vec(v) => v.iter().for_each(|s| collect_text(s, out)),
        _ => {}
    }
}

fn texts(out: &Out) -> Vec<String> {
    let mut v = vec![];
    for ClippedShape { shape, .. } in &out.shapes {
        collect_text(shape, &mut v);
    }
    v
}

fn count_shapes(out: &Out, pred: &dyn Fn(&Shape) -> bool) -> usize {
    fn walk(s: &Shape, pred: &dyn Fn(&Shape) -> bool) -> usize {
        match s {
            Shape::Vec(v) => v.iter().map(|s| walk(s, pred)).sum(),
            s => pred(s) as usize,
        }
    }
    out.shapes.iter().map(|c| walk(&c.shape, pred)).sum()
}

fn all_kinds_scene() -> Scene {
    scene(&[
        json!({"$adv":"view","id":"t","kind":"text","title":"Notes"}),
        json!({"$adv":"snapshot","id":"t","data":{"text":"hello\nworld"}}),
        json!({"$adv":"view","id":"g","kind":"grid","props":{"palette":{"#":"#555555","O":"good"}}}),
        json!({"$adv":"snapshot","id":"g","data":{"rows":["#..O","..#.","O..#"]}}),
        json!({"$adv":"patch","id":"g","ops":[
            {"op":"highlight","cells":[[1,1],[2,1]],"style":"path"},
            {"op":"marker","x":0,"y":1,"label":"^","style":"current"}]}),
        json!({"$adv":"view","id":"a","kind":"array"}),
        json!({"$adv":"snapshot","id":"a","data":{"items":[5,3,8,1]}}),
        json!({"$adv":"patch","id":"a","ops":[{"op":"pointer","name":"lo","i":0},{"op":"pointer","name":"hi","i":4},
            {"op":"highlight","indices":[1],"style":"current"}]}),
        json!({"$adv":"view","id":"m","kind":"map"}),
        json!({"$adv":"snapshot","id":"m","data":{"entries":[["ax",1],["bx","two"]]}}),
        json!({"$adv":"patch","id":"m","ops":[{"op":"highlight","keys":["bx"],"style":"bad"}]}),
        json!({"$adv":"view","id":"tr","kind":"tree"}),
        json!({"$adv":"snapshot","id":"tr","data":{"nodes":[{"id":"r","label":"root"},{"id":"c","label":"child","parent":"r"}]}}),
        json!({"$adv":"patch","id":"tr","ops":[{"op":"highlight","ids":["c"],"style":"visited"}]}),
        json!({"$adv":"view","id":"gr","kind":"graph","props":{"directed":true}}),
        json!({"$adv":"snapshot","id":"gr","data":{"nodes":[{"id":"a"},{"id":"b"},{"id":"c"}],
            "edges":[{"from":"a","to":"b","label":"1"},{"from":"b","to":"c"}]}}),
        json!({"$adv":"patch","id":"gr","ops":[{"op":"highlight","nodes":["b"],"edges":[["a","b"]],"style":"path"}]}),
        json!({"$adv":"view","id":"c","kind":"code"}),
        json!({"$adv":"snapshot","id":"c","data":{"lines":["inc a","jnz a -1","hlt"],"pc":1}}),
        json!({"$adv":"patch","id":"c","ops":[{"op":"annotate","line":1,"text":"loop"}]}),
        json!({"$adv":"view","id":"mem","kind":"memory","props":{"width":4}}),
        json!({"$adv":"snapshot","id":"mem","data":{"cells":[1,2,3,4,5,6,-7],"base":100}}),
        json!({"$adv":"patch","id":"mem","ops":[{"op":"pointer","name":"ip","addr":101},{"op":"highlight","addrs":[102],"style":"good"}]}),
        json!({"$adv":"view","id":"s","kind":"series"}),
        json!({"$adv":"snapshot","id":"s","data":{"series":{"cost":[1,4,2,8],"path":[0,1,1,2]}}}),
        json!({"$adv":"view","id":"x","kind":"mystery"}),
        json!({"$adv":"snapshot","id":"x","data":{"weird":[1,2]}}),
        json!({"$adv":"value","name":"steps","value":42}),
        json!({"$adv":"progress","done":3,"total":10,"label":"part"}),
        json!({"$adv":"layout","root":{"split":"h","weights":[2,1],"children":[
            {"split":"v","children":[{"view":"g"},{"view":"gr"},{"view":"s"},{"view":"t"},{"view":"nope"}]},
            {"split":"v","children":[{"view":"a"},{"view":"m"},{"view":"tr"},{"view":"c"},{"view":"mem"},{"view":"x"}]}]}}),
    ])
}

#[test]
fn builtin_registers_every_kind() {
    let r = EguiRegistry::builtin();
    for k in adv_protocol::views::kinds::ALL {
        assert!(r.get(k).is_some(), "{k}");
    }
}

#[test]
fn scene_with_every_kind_renders() {
    let reg = EguiRegistry::builtin();
    let sc = all_kinds_scene();
    let ctx = Context::default();
    let mut ctxs = BTreeMap::new();
    let mut out = None;
    for _ in 0..3 {
        out = Some(frame(&ctx, vec![], &mut |ui| reg.scene_ui(&sc, ui, &mut ctxs)));
    }
    let out = out.unwrap();
    let t = texts(&out);
    let has = |s: &str| t.iter().any(|x| x.contains(s));
    // titles / ids and kind badges
    assert!(has("Notes") && has("text") && has("grid") && has("graph") && has("memory"));
    // values strip and progress
    assert!(has("steps:") && has("42") && has("part 3/10"));
    // content of several renderers
    assert!(has("hello"), "text");
    assert!(has("^lo") && has("^hi"), "array pointers");
    assert!(has("bx") && has("two"), "map");
    assert!(has("root") && has("child"), "tree");
    assert!(has("jnz a -1") && has("; loop") && has("▶"), "code");
    assert!(has("ip=101"), "memory pointers");
    assert!(has("cost"), "series legend");
    assert!(has("missing view \"nope\""));
    assert!(has("mystery (raw JSON)") && has("\"weird\""), "json fallback");
    // grid glyph + marker at zoom 1
    assert!(has("O") && has("^"));
    // ctxs got created for every placed view
    assert_eq!(ctxs.len(), 10, "one per placed, existing view");
    assert_eq!(ctxs["g"].id_salt, "g");
}

#[test]
fn default_layout_and_horizontal_weights() {
    let reg = EguiRegistry::builtin();
    let mut sc = scene(&[
        json!({"$adv":"view","id":"l","kind":"text"}),
        json!({"$adv":"snapshot","id":"l","data":{"text":"LEFTSIDE"}}),
        json!({"$adv":"view","id":"r","kind":"text"}),
        json!({"$adv":"snapshot","id":"r","data":{"text":"RIGHTSIDE"}}),
    ]);
    let ctx = Context::default();
    let mut ctxs = BTreeMap::new();
    // default: stacked vertically
    let find = |out: &Out, needle: &str| -> Option<Rect> {
        fn walk(s: &Shape, needle: &str) -> Option<Rect> {
            match s {
                // Layout position (pos + galley size), not glyph ink bounds: ink bounds vary by a
                // fraction with font features enabled elsewhere in the workspace.
                Shape::Text(t) if t.galley.text() == needle => Some(Rect::from_min_size(t.pos, t.galley.size())),
                Shape::Vec(v) => v.iter().find_map(|s| walk(s, needle)),
                _ => None,
            }
        }
        out.shapes.iter().find_map(|c| walk(&c.shape, needle))
    };
    let out = frame(&ctx, vec![], &mut |ui| reg.scene_ui(&sc, ui, &mut ctxs));
    let (l, r) = (find(&out, "LEFTSIDE").unwrap(), find(&out, "RIGHTSIDE").unwrap());
    assert!(r.min.y > l.min.y + 100.0, "{l:?} {r:?}");
    assert!((r.min.x - l.min.x).abs() < 1.0);

    let msg: Message = serde_json::from_value(
        json!({"$adv":"layout","root":{"split":"h","weights":[3,1],"children":[{"view":"l"},{"view":"r"}]}}),
    )
    .unwrap();
    sc.apply(&KindRegistry::builtin(), &msg).unwrap();
    let out = frame(&ctx, vec![], &mut |ui| reg.scene_ui(&sc, ui, &mut ctxs));
    let (l, r) = (find(&out, "LEFTSIDE").unwrap(), find(&out, "RIGHTSIDE").unwrap());
    assert!((r.min.y - l.min.y).abs() < 1.0);
    // 3:1 of ~1184 px → right column starts ~ 3/4 across
    assert!(r.min.x > 800.0 && r.min.x < 950.0, "{r:?}");
}

fn grid_scene(w: usize, h: usize) -> Scene {
    let rows: Vec<String> =
        (0..h).map(|y| (0..w).map(|x| if (x * 7 + y * 3) % 11 == 0 { '#' } else { '.' }).collect()).collect();
    let cells: Vec<Value> = (0..w.min(h)).map(|i| json!([i, i])).collect();
    scene(&[
        json!({"$adv":"view","id":"g","kind":"grid"}),
        json!({"$adv":"snapshot","id":"g","data":{"rows":rows}}),
        json!({"$adv":"patch","id":"g","ops":[{"op":"highlight","cells":cells,"style":"path"}]}),
    ])
}

#[test]
fn grid_interaction_zoom_pan_hover() {
    let reg = EguiRegistry::builtin();
    let sc = grid_scene(10, 6);
    let v = sc.view("g").unwrap();
    let ctx = Context::default();
    ctx.global_style_mut(|s| s.interaction.tooltip_delay = 0.0);
    let mut ectx = EguiCtx { id_salt: "s/g".into(), ..Default::default() };
    frame(&ctx, vec![], &mut |ui| reg.view_ui(v, ui, &mut ectx));
    let z0 = ectx.zoom;
    assert!(z0 > 1.0 && z0 <= adv_viz_egui::grid::GRID_MAX_FIRST_ZOOM, "small grid is enlarged to fit: {z0}");

    // Hover the canvas centre: the (enlarged, centred) grid always covers it.
    let mut out = None;
    for _ in 0..4 {
        out = Some(frame(&ctx, vec![Event::PointerMoved(pos2(600.0, 420.0))], &mut |ui| reg.view_ui(v, ui, &mut ectx)));
    }
    let t = texts(&out.unwrap());
    assert!(t.iter().any(|s| s.starts_with('(') && s.contains(", ")), "tooltip coords: {t:?}");
    assert!(t.iter().any(|s| s.starts_with("value: ")), "tooltip value: {t:?}");

    // ctrl+scroll / pinch zoom about the pointer
    frame(&ctx, vec![Event::PointerMoved(pos2(600.0, 420.0)), Event::Zoom(2.0)], &mut |ui| {
        reg.view_ui(v, ui, &mut ectx)
    });
    assert!((ectx.zoom - z0 * 2.0).abs() < 1e-3, "zoom {} (from {z0})", ectx.zoom);
    assert!(ectx.pan != egui::Vec2::ZERO, "zoom about pointer adjusts pan");
}

/// Regression (seen in the real app): the first-display fit was computed once, so shrinking the
/// window left the centred grid off-screen. An untouched view must re-fit on resize.
#[test]
fn grid_refits_on_resize_until_user_zooms() {
    let reg = EguiRegistry::builtin();
    let sc = grid_scene(4, 2);
    let v = sc.view("g").unwrap();
    let ctx = Context::default();
    let mut ectx = EguiCtx { id_salt: "s/resize".into(), ..Default::default() };
    let run = |size: egui::Vec2, ectx: &mut EguiCtx| {
        let raw = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)), ..Default::default() };
        let _ = finish(ctx.run_ui(raw, |ui| {
            egui::CentralPanel::default().show(ui, |ui| reg.view_ui(v, ui, ectx));
        }));
    };
    run(vec2(1200.0, 800.0), &mut ectx);
    let big = (ectx.zoom, ectx.pan);
    run(vec2(600.0, 300.0), &mut ectx);
    assert_ne!((ectx.zoom, ectx.pan), big, "untouched view re-fits after a resize");
    let cell = adv_viz_egui::grid::GRID_BASE_CELL * ectx.zoom;
    let grid_end = ectx.pan + vec2(4.0, 2.0) * cell;
    assert!(ectx.pan.x >= 0.0 && ectx.pan.y >= 0.0 && grid_end.x <= 600.0 && grid_end.y <= 300.0, "{ectx:?}");
    // Once the user zooms, resizes no longer move the view.
    ectx.zoom *= 1.5;
    let manual = (ectx.zoom, ectx.pan);
    run(vec2(900.0, 500.0), &mut ectx);
    assert_eq!((ectx.zoom, ectx.pan), manual);
}

#[test]
fn big_grid_auto_fits_and_uses_texture() {
    let renderer = Arc::new(GridRenderer::new());
    let mut reg = EguiRegistry::builtin();
    reg.register(renderer.clone());
    let sc = grid_scene(1000, 1000);
    let v = sc.view("g").unwrap();
    let ctx = Context::default();
    let mut ectx = EguiCtx { id_salt: "big".into(), ..Default::default() };
    let out = frame(&ctx, vec![], &mut |ui| reg.view_ui(v, ui, &mut ectx));
    assert!(ectx.zoom < 0.1, "auto-fit zoom {}", ectx.zoom);
    assert_eq!(renderer.cached_textures(), 1);
    let meshes_with_tex =
        count_shapes(&out, &|s| matches!(s, Shape::Mesh(m) if m.texture_id != egui::TextureId::default()));
    let rects_with_tex = count_shapes(&out, &|s| matches!(s, Shape::Rect(r) if r.brush.is_some()));
    assert!(meshes_with_tex + rects_with_tex >= 1, "textured shape drawn");
    assert!(out.uploads > 0, "texture uploaded");
    // Unchanged content → no re-upload.
    let out2 = frame(&ctx, vec![], &mut |ui| reg.view_ui(v, ui, &mut ectx));
    assert_eq!(out2.uploads, 0, "cached texture reused");

    // Zoomed in → culled shapes path; text count bounded by the visible cells.
    ectx.zoom = 1.0;
    ectx.pan = egui::Vec2::ZERO;
    let out3 = frame(&ctx, vec![], &mut |ui| reg.view_ui(v, ui, &mut ectx));
    let glyphs = texts(&out3).iter().filter(|s| s.as_str() == "#").count();
    assert!(glyphs > 0 && glyphs < 5000, "{glyphs}");
}

#[test]
fn custom_renderer_and_missing_renderer_fallback() {
    struct Dummy;
    impl EguiRenderer for Dummy {
        fn kind(&self) -> &'static str {
            "text"
        }
        fn ui(&self, _state: &dyn adv_viz::ViewState, ui: &mut egui::Ui, _ctx: &mut EguiCtx) {
            ui.label("CUSTOM-RENDERER");
        }
    }
    let sc = scene(&[
        json!({"$adv":"view","id":"t","kind":"text"}),
        json!({"$adv":"snapshot","id":"t","data":{"text":"zzz"}}),
    ]);
    let ctx = Context::default();
    let mut reg = EguiRegistry::builtin();
    reg.register(Arc::new(Dummy));
    let mut e = EguiCtx::default();
    let out = frame(&ctx, vec![], &mut |ui| reg.view_ui(sc.view("t").unwrap(), ui, &mut e));
    assert!(texts(&out).iter().any(|s| s == "CUSTOM-RENDERER"));
    assert_eq!(e.id_salt, "t");

    // A registered kind without an egui renderer falls back to its state JSON.
    let empty = EguiRegistry::default();
    let out = frame(&ctx, vec![], &mut |ui| empty.view_ui(sc.view("t").unwrap(), ui, &mut e));
    let t = texts(&out);
    assert!(t.iter().any(|s| s.contains("no egui renderer")), "{t:?}");
    assert!(t.iter().any(|s| s.contains("zzz")));
}

#[test]
fn timeline_widget() {
    let ctx = Context::default();
    let (mut cur, mut playing) = (7usize, true);
    let mut resp = None;
    frame(&ctx, vec![], &mut |ui| {
        resp = Some(adv_viz_egui::timeline_ui(ui, 5, &mut cur, &mut playing, |i| Some(format!("frame-{i}"))));
    });
    // clamped to 4 (last) then playback stops at the end
    assert_eq!(cur, 4);
    assert!(!playing);
    assert!(resp.unwrap().changed);
    let (mut cur, mut playing) = (1usize, true);
    let out = frame(&ctx, vec![], &mut |ui| {
        adv_viz_egui::timeline_ui(ui, 5, &mut cur, &mut playing, |i| Some(format!("frame-{i}")));
    });
    assert_eq!(cur, 2);
    assert!(texts(&out).iter().any(|s| s == "frame-2"));
    let (mut cur, mut playing) = (3usize, false);
    frame(&ctx, vec![], &mut |ui| {
        adv_viz_egui::timeline_ui(ui, 0, &mut cur, &mut playing, |_| None);
    });
    assert_eq!(cur, 0);
}

#[test]
fn empty_and_degenerate_states_do_not_panic() {
    let reg = EguiRegistry::builtin();
    let msgs: Vec<Value> =
        adv_protocol::views::kinds::ALL.iter().map(|k| json!({"$adv":"view","id":k,"kind":k})).collect();
    let sc = scene(&msgs);
    let ctx = Context::default();
    let mut ctxs = BTreeMap::new();
    for _ in 0..2 {
        let _ = frame(&ctx, vec![], &mut |ui| reg.scene_ui(&sc, ui, &mut ctxs));
    }
    // tiny area
    let _ = finish(ctx.run_ui(
        RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(30.0, 20.0))), ..Default::default() },
        |ui| reg.scene_ui(&sc, ui, &mut ctxs),
    ));
    // empty scene
    let _ = frame(&ctx, vec![], &mut |ui| reg.scene_ui(&Scene::default(), ui, &mut ctxs));
}

/// `cargo test -p adv-viz-egui --release --test render -- --ignored --nocapture`
#[test]
#[ignore]
fn perf_1000x1000_grid_frame() {
    let reg = EguiRegistry::builtin();
    let sc = grid_scene(1000, 1000);
    let v = sc.view("g").unwrap();
    let ctx = Context::default();
    for (label, zoom) in
        [("fitted (texture)", None), ("zoom 1 (shapes+glyphs)", Some(1.0)), ("zoom 0.25 (shapes)", Some(0.25))]
    {
        let mut e = EguiCtx { id_salt: label.into(), ..Default::default() };
        if let Some(z) = zoom {
            e.zoom = z;
            e.pan = vec2(-0.1, -0.1);
        }
        let t0 = Instant::now();
        let _ = frame(&ctx, vec![], &mut |ui| reg.view_ui(v, ui, &mut e));
        let first = t0.elapsed();
        let n = 20;
        let t0 = Instant::now();
        let mut prims = 0;
        for _ in 0..n {
            let out = frame(&ctx, vec![Event::PointerMoved(pos2(400.0, 400.0))], &mut |ui| reg.view_ui(v, ui, &mut e));
            // Include tessellation, which is where shape-heavy frames pay.
            prims = ctx.tessellate(out.shapes, 1.0).len();
        }
        let avg = t0.elapsed() / n;
        println!(
            "1000x1000 grid, {label}: first frame {first:?}, steady frame incl. tessellation {avg:?} (zoom {}, {prims} primitives)",
            e.zoom
        );
        assert!(avg.as_millis() < 250, "{label}: {avg:?}");
    }
}
