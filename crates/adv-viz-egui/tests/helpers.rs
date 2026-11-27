//! Pure helper tests: styles, split ratios, grid culling/fit/zoom math, graph layout.

use adv_protocol::{Message, SplitDir};
use adv_viz::primitives::GraphState;
use adv_viz::{KindRegistry, Scene};
use adv_viz_egui::*;
use egui::{Color32, Rect, Vec2, pos2, vec2};
use serde_json::json;

#[test]
fn style_color_named_hex_and_hashed() {
    let expect = [
        ("current", 0xffcc00),
        ("frontier", 0x4da6ff),
        ("visited", 0x3a5f7a),
        ("path", 0x33cc66),
        ("good", 0x2ecc71),
        ("bad", 0xe74c3c),
        ("dim", 0x666666),
    ];
    for (name, rgb) in expect {
        let c = style_color(name);
        assert_eq!((c.r(), c.g(), c.b()), ((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8), "{name}");
    }
    // Every protocol style name is covered by the fixed palette.
    for s in adv_protocol::views::styles::ALL {
        assert!(NAMED_STYLES.iter().any(|(n, _)| n == s), "{s}");
    }
    assert_eq!(style_color("#102030"), Color32::from_rgb(0x10, 0x20, 0x30));
    assert_eq!(style_color("#ABCDEF"), Color32::from_rgb(0xab, 0xcd, 0xef));
    assert_eq!(parse_hex_color("#12345"), None);
    assert_eq!(parse_hex_color("#12345g"), None);
    assert_eq!(parse_hex_color("123456"), None);

    // FNV-1a 32 reference vectors.
    assert_eq!(fnv1a32(b""), 0x811c9dc5);
    assert_eq!(fnv1a32(b"a"), 0xe40c292c);
    assert_eq!(fnv1a32(b"foobar"), 0xbf9cf968);
    for name in ["wall", "seen", "x", "#zzzzzz", "Current", ""] {
        let i = (fnv1a32(name.as_bytes()) % 12) as usize;
        assert_eq!(style_color(name), HASH_PALETTE[i], "{name}");
        assert_eq!(style_color(name), style_color(name));
    }
    // "a" → 0xe40c292c % 12 = 4 → #f58231
    assert_eq!(style_color("a"), Color32::from_rgb(0xf5, 0x82, 0x31));
    assert_eq!(contrast_text_color(style_color("current")), Color32::BLACK);
    assert_eq!(contrast_text_color(style_color("visited")), Color32::WHITE);
}

#[test]
fn split_ratios() {
    assert_eq!(split_sizes(100.0, 2, &[], 0.0), vec![50.0, 50.0]);
    assert_eq!(split_sizes(100.0, 2, &[3.0, 1.0], 0.0), vec![75.0, 25.0]);
    // gap is removed first
    assert_eq!(split_sizes(104.0, 2, &[1.0, 1.0], 4.0), vec![50.0, 50.0]);
    // missing / bad weights count as 1
    assert_eq!(split_sizes(90.0, 3, &[1.0, f32::NAN], 0.0), vec![30.0, 30.0, 30.0]);
    assert_eq!(split_sizes(90.0, 3, &[-2.0, 1.0, 1.0], 0.0), vec![30.0, 30.0, 30.0]);
    assert_eq!(split_sizes(100.0, 2, &[0.0, 1.0], 0.0), vec![0.0, 100.0]);
    assert_eq!(split_sizes(100.0, 2, &[0.0, 0.0], 0.0), vec![50.0, 50.0]);
    assert_eq!(split_sizes(2.0, 3, &[], 4.0), vec![0.0, 0.0, 0.0]);
    assert!(split_sizes(10.0, 0, &[], 4.0).is_empty());

    let r = Rect::from_min_size(pos2(10.0, 20.0), vec2(204.0, 100.0));
    let h = split_rects(r, SplitDir::Horizontal, 2, &[1.0, 3.0], 4.0);
    assert_eq!(h[0], Rect::from_min_max(pos2(10.0, 20.0), pos2(60.0, 120.0)));
    assert_eq!(h[1], Rect::from_min_max(pos2(64.0, 20.0), pos2(214.0, 120.0)));
    let v = split_rects(r, SplitDir::Vertical, 2, &[], 0.0);
    assert_eq!(v[0], Rect::from_min_max(pos2(10.0, 20.0), pos2(214.0, 70.0)));
    assert_eq!(v[1], Rect::from_min_max(pos2(10.0, 70.0), pos2(214.0, 120.0)));
}

#[test]
fn grid_visible_range_culling() {
    let view = vec2(100.0, 50.0);
    // no pan, 10 px cells: 10 x 5 cells visible
    assert_eq!(visible_range(view, Vec2::ZERO, 10.0, 1000, 1000), (0..10, 0..5));
    // partial cells count
    assert_eq!(visible_range(view, vec2(-5.0, -5.0), 10.0, 1000, 1000), (0..11, 0..6));
    // panned far right/down
    assert_eq!(visible_range(view, vec2(-500.0, -200.0), 10.0, 1000, 1000), (50..60, 20..25));
    // clamped to grid size
    assert_eq!(visible_range(view, Vec2::ZERO, 10.0, 3, 2), (0..3, 0..2));
    // grid entirely off-screen
    assert_eq!(visible_range(view, vec2(200.0, 0.0), 10.0, 5, 5).0, 0..0);
    assert_eq!(visible_range(view, vec2(-1000.0, 0.0), 10.0, 5, 5).0, 0..0);
    // degenerate
    assert_eq!(visible_range(view, Vec2::ZERO, 0.0, 5, 5), (0..0, 0..0));
    assert_eq!(visible_range(view, Vec2::ZERO, 10.0, 0, 5), (0..0, 0..0));
    // tiny cells over a 1000x1000 grid: everything
    assert_eq!(visible_range(vec2(800.0, 800.0), Vec2::ZERO, 0.8, 1000, 1000), (0..1000, 0..1000));
}

#[test]
fn grid_fit_zoom_and_cell_at() {
    let (z, p) = fit_view(vec2(200.0, 100.0), 10, 10, 16.0);
    // cell = min(20, 10) = 10 → zoom 10/16, grid 100x100 centred horizontally
    assert!((z - 10.0 / 16.0).abs() < 1e-6);
    assert_eq!(p, vec2(50.0, 0.0));
    assert_eq!(fit_view(vec2(200.0, 100.0), 0, 10, 16.0), (1.0, Vec2::ZERO));
    let (z, _) = fit_view(vec2(800.0, 800.0), 1000, 1000, 16.0);
    assert!((z * 16.0 - 0.8).abs() < 1e-5);

    // zoom about an anchor keeps the anchored content point fixed
    let (zoom, pan) = (1.0, vec2(10.0, 20.0));
    let anchor = vec2(50.0, 60.0);
    let content = (anchor - pan) / zoom;
    let (z2, p2) = zoom_about(zoom, pan, 2.0, anchor, 0.1, 10.0);
    assert_eq!(z2, 2.0);
    assert!(((p2 + content * z2) - anchor).length() < 1e-4);
    // clamped
    let (z3, p3) = zoom_about(8.0, pan, 4.0, anchor, 0.1, 10.0);
    assert_eq!(z3, 10.0);
    assert!(((p3 + (anchor - pan) / 8.0 * z3) - anchor).length() < 1e-3);
    // invalid factor is a no-op
    assert_eq!(zoom_about(1.0, pan, 0.0, anchor, 0.1, 10.0), (1.0, pan));

    assert_eq!(cell_at(vec2(25.0, 5.0), Vec2::ZERO, 10.0, 5, 5), Some((2, 0)));
    assert_eq!(cell_at(vec2(25.0, 5.0), vec2(20.0, 0.0), 10.0, 5, 5), Some((0, 0)));
    assert_eq!(cell_at(vec2(5.0, 5.0), vec2(20.0, 0.0), 10.0, 5, 5), None);
    assert_eq!(cell_at(vec2(55.0, 5.0), Vec2::ZERO, 10.0, 5, 5), None);
}

fn graph(directed: bool, nodes: serde_json::Value, edges: serde_json::Value) -> GraphState {
    let reg = KindRegistry::builtin();
    let mut s = Scene::default();
    let msgs = [
        json!({"$adv":"view","id":"g","kind":"graph","props":{"directed":directed}}),
        json!({"$adv":"snapshot","id":"g","data":{"nodes":nodes,"edges":edges}}),
    ];
    for m in msgs {
        s.apply(&reg, &serde_json::from_value::<Message>(m).unwrap()).unwrap();
    }
    s.state_as::<GraphState>("g").unwrap().clone()
}

#[test]
fn graph_auto_layout_deterministic() {
    let g = graph(
        true,
        json!([{"id":"a"},{"id":"b"},{"id":"c"},{"id":"d"},{"id":"e"}]),
        json!([{"from":"a","to":"b"},{"from":"a","to":"c"},{"from":"b","to":"d"},{"from":"c","to":"d"}]),
    );
    let l1 = graph_layout(&g);
    let l2 = graph_layout(&g.clone());
    assert_eq!(l1, l2);
    assert_eq!(l1.len(), 5);
    // layers: a, e (roots) = 0; b, c = 1; d = 2
    assert!((l1[0].y - l1[4].y).abs() < 1e-6);
    assert!(l1[1].y > l1[0].y && (l1[1].y - l1[2].y).abs() < 1e-6);
    assert!(l1[3].y > l1[1].y);
    assert!(l1[1].x < l1[2].x);
    for p in &l1 {
        assert!((0.0..=1.0).contains(&p.x) && (0.0..=1.0).contains(&p.y));
    }

    // undirected → circle in insertion order, first at the top
    let u = graph(false, json!([{"id":"a"},{"id":"b"},{"id":"c"},{"id":"d"}]), json!([]));
    let lu = graph_layout(&u);
    assert!((lu[0].x - 0.5).abs() < 1e-5 && lu[0].y < 0.1);
    assert!(lu[1].x > 0.9);

    // positioned → normalized, aspect kept
    let p = graph(false, json!([{"id":"a","x":0,"y":0},{"id":"b","x":10,"y":5}]), json!([]));
    let lp = graph_layout(&p);
    assert!((lp[0].x - 0.05).abs() < 1e-5 && (lp[1].x - 0.95).abs() < 1e-5);
    assert!(((lp[1].y - lp[0].y) - 0.45).abs() < 1e-5);

    // cycle without roots still lays everything out
    let c = graph(true, json!([{"id":"a"},{"id":"b"}]), json!([{"from":"a","to":"b"},{"from":"b","to":"a"}]));
    let lc = graph_layout(&c);
    assert!(lc[0].y < lc[1].y);
}

#[test]
fn series_decimation_and_breaks() {
    use adv_viz_egui::simple::series_polylines;
    let plot = Rect::from_min_size(pos2(0.0, 0.0), vec2(100.0, 100.0));
    let ys: Vec<f64> = (0..10).map(f64::from).collect();
    let l = series_polylines(&ys, 10, (0.0, 9.0), plot);
    assert_eq!(l.len(), 1);
    assert_eq!(l[0].len(), 10);
    assert_eq!(l[0][0], pos2(0.0, 100.0));
    assert_eq!(l[0][9], pos2(100.0, 0.0));
    let big: Vec<f64> = (0..100_000).map(|i| (i % 7) as f64).collect();
    let l = series_polylines(&big, big.len(), (0.0, 6.0), plot);
    let n: usize = l.iter().map(Vec::len).sum();
    assert!(n <= 2 * 101, "{n}");
    let gaps = [1.0, f64::NAN, 2.0, 3.0];
    assert_eq!(series_polylines(&gaps, 4, (0.0, 3.0), plot).len(), 2);
}

#[test]
fn misc_helpers() {
    use adv_viz_egui::simple::{format_radix, scroll_into_view};
    assert_eq!(format_radix(255, 16), "ff");
    assert_eq!(format_radix(-255, 16), "-ff");
    assert_eq!(format_radix(5, 2), "101");
    assert_eq!(format_radix(i64::MIN, 10), "-9223372036854775808");
    assert_eq!(scroll_into_view(5, 10.0, 0.0, 100.0), None);
    assert_eq!(scroll_into_view(20, 10.0, 0.0, 90.0), Some(170.0));
    assert_eq!(scroll_into_view(0, 10.0, 50.0, 90.0), Some(0.0));
    assert!(widgets::pretty_json(&json!({"a": "x".repeat(100)}), 20).contains("more bytes"));
}

#[test]
fn tree_rows_respect_collapsed() {
    use adv_viz::primitives::TreeState;
    use adv_viz_egui::simple::visible_tree_rows;
    use std::collections::HashSet;
    let reg = KindRegistry::builtin();
    let mut s = Scene::default();
    for m in [
        json!({"$adv":"view","id":"t","kind":"tree"}),
        json!({"$adv":"snapshot","id":"t","data":{"nodes":[
            {"id":"r","label":"R"},{"id":"a","label":"A","parent":"r"},{"id":"a1","label":"A1","parent":"a"},
            {"id":"b","label":"B","parent":"r"},{"id":"z","label":"Z"}]}}),
    ] {
        s.apply(&reg, &serde_json::from_value::<Message>(m).unwrap()).unwrap();
    }
    let t = s.state_as::<TreeState>("t").unwrap();
    let ids =
        |c: &HashSet<String>| visible_tree_rows(t, c).into_iter().map(|(d, id)| format!("{d}{id}")).collect::<Vec<_>>();
    assert_eq!(ids(&HashSet::new()), ["0r", "1a", "2a1", "1b", "0z"]);
    assert_eq!(ids(&HashSet::from(["a".to_string()])), ["0r", "1a", "1b", "0z"]);
    assert_eq!(ids(&HashSet::from(["r".to_string()])), ["0r", "0z"]);
}
