use adv_protocol::{LayoutNode, Message, SplitDir};
use adv_viz::{KindRegistry, Scene, ViewState};
use adv_viz_tui::kinds::{downsample, follow_offset};
use adv_viz_tui::*;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Color;
use ratatui::widgets::Widget;
use serde_json::{Value, json};
use std::collections::BTreeMap;

fn state(kind: &str, props: Value, data: Value, ops: Value) -> Box<dyn ViewState> {
    let reg = KindRegistry::builtin();
    let mut s = reg.get(kind).unwrap().init(&props).unwrap();
    if !data.is_null() {
        s.apply_snapshot(&data).unwrap();
    }
    if let Value::Array(ops) = ops {
        s.apply_patch(&ops).unwrap();
    }
    s
}

fn render(kind: &str, s: &dyn ViewState, w: u16, h: u16, ctx: &mut TuiCtx) -> Buffer {
    let area = Rect::new(0, 0, w, h);
    let mut buf = Buffer::empty(area);
    TuiRegistry::builtin().get(kind).unwrap().render(s, area, &mut buf, ctx);
    buf
}

fn row(buf: &Buffer, y: u16) -> String {
    (buf.area.x..buf.area.right()).map(|x| buf[(x, y)].symbol()).collect()
}

fn sym(buf: &Buffer, x: u16, y: u16) -> &str {
    buf[(x, y)].symbol()
}

fn rgb(hex: &str) -> Color {
    let v = u32::from_str_radix(&hex[1..], 16).unwrap();
    Color::Rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

// ------------------------------------------------------------------ style_color

#[test]
fn style_color_rules() {
    let table = [
        ("current", "#ffcc00"),
        ("frontier", "#4da6ff"),
        ("visited", "#3a5f7a"),
        ("path", "#33cc66"),
        ("good", "#2ecc71"),
        ("bad", "#e74c3c"),
        ("dim", "#666666"),
    ];
    for (name, hex) in table {
        assert_eq!(style_color(name), rgb(hex), "{name}");
    }
    assert_eq!(style_color("#555555"), Color::Rgb(0x55, 0x55, 0x55));
    assert_eq!(style_color("#A0b1C2"), Color::Rgb(0xa0, 0xb1, 0xc2));
    // FNV-1a test vectors.
    assert_eq!(fnv1a32(""), 0x811c_9dc5);
    assert_eq!(fnv1a32("a"), 0xe40c_292c);
    assert_eq!(fnv1a32("foobar"), 0xbf9c_f968);
    let pal = [
        "#e6194b", "#3cb44b", "#ffe119", "#4363d8", "#f58231", "#911eb4", "#46f0f0", "#f032e6", "#bcf60c", "#fabebe",
        "#008080", "#e6beff",
    ];
    for name in ["foo", "wall", "elf-3", "#12", "#gggggg", "Current"] {
        let c = style_color(name);
        assert_eq!(c, rgb(pal[(fnv1a32(name) % 12) as usize]), "{name}");
        assert_eq!(c, style_color(name), "stable");
    }
    assert!(matches!(style_color("x"), Color::Rgb(..)));
}

// ------------------------------------------------------------------ grid

#[test]
fn grid_values_palette_highlights_markers() {
    let s = state(
        "grid",
        json!({"palette": {"#": "#555555", "O": "good"}}),
        json!({"rows": ["#..", ".O.", "..."]}),
        json!([
            {"op": "highlight", "cells": [[1, 0]], "style": "path"},
            {"op": "marker", "x": 0, "y": 2, "label": "^", "style": "bad"}
        ]),
    );
    let buf = render("grid", s.as_ref(), 10, 5, &mut TuiCtx::default());
    assert_eq!(row(&buf, 0), "#..       ");
    assert_eq!(buf[(0, 0)].fg, Color::Rgb(0x55, 0x55, 0x55));
    assert_eq!(sym(&buf, 1, 1), "O");
    assert_eq!(buf[(1, 1)].fg, style_color("good"));
    assert_eq!(buf[(1, 0)].bg, style_color("path"));
    assert_eq!(buf[(1, 0)].fg, Color::Black, "contrast on a light bg");
    assert_eq!(buf[(2, 0)].bg, Color::Reset);
    assert_eq!(sym(&buf, 0, 2), "^");
    assert_eq!(buf[(0, 2)].fg, style_color("bad"));
    // Fits: no status line, not compact.
    assert_eq!(row(&buf, 4).trim(), "");
}

#[test]
fn grid_cell_width_and_rulers() {
    let s = state(
        "grid",
        json!({"cell_width": 3, "rulers": true}),
        json!({"cells": [["1", "22"], ["333", "4444"]]}),
        Value::Null,
    );
    let buf = render("grid", s.as_ref(), 12, 4, &mut TuiCtx::default());
    // gutter = digits(1) + 1 = 2; top ruler on row 0.
    assert_eq!(row(&buf, 0), "  0  1      ");
    assert_eq!(row(&buf, 1), "0   1 22    ");
    assert_eq!(row(&buf, 2), "1 333444    ", "too-wide cells are truncated");

    let s = state("grid", json!({"rulers": true}), json!({"rows": ["a".repeat(25)]}), Value::Null);
    let buf = render("grid", s.as_ref(), 30, 3, &mut TuiCtx::default());
    let r0 = row(&buf, 0);
    // labels every 5 columns (two-digit labels need 3 columns of spacing)
    assert_eq!(&r0[2..], "0    5    10   15   20      ");
}

#[test]
fn grid_scroll_and_position_indicator() {
    let rows: Vec<String> =
        (0..50).map(|y| (0..50).map(|x| char::from(b'a' + ((x + y) % 26) as u8)).collect()).collect();
    let s = state("grid", json!({}), json!({"rows": rows}), Value::Null);
    let mut ctx = TuiCtx { scroll: (100, 100), ..Default::default() };
    let buf = render("grid", s.as_ref(), 30, 5, &mut ctx);
    // 4 visible rows (last line is the indicator), 30 columns: max scroll (20, 46).
    assert_eq!(ctx.scroll, (20, 46));
    assert_eq!(sym(&buf, 0, 0), String::from(char::from(b'a' + ((20 + 46) % 26) as u8)));
    assert!(row(&buf, 4).contains("x 20-49/50"), "{:?}", row(&buf, 4));
    assert!(!row(&buf, 4).contains("compact"));

    let mut ctx = TuiCtx { scroll: (3, 2), ..Default::default() };
    let buf = render("grid", s.as_ref(), 30, 5, &mut ctx);
    assert_eq!(sym(&buf, 0, 0), "f");
    assert!(row(&buf, 4).contains("y 2-5/50"));
}

#[test]
fn grid_compact_mode() {
    let rows: Vec<String> =
        (0..20).map(|y| (0..20).map(|x| if (x + y) % 2 == 0 { '#' } else { 'O' }).collect()).collect();
    let props = json!({"palette": {"#": "#555555", "O": "good"}});
    let s = state(
        "grid",
        props.clone(),
        json!({"rows": rows}),
        json!([{"op": "highlight", "cells": [[1, 0]], "style": "bad"}]),
    );
    let buf = render("grid", s.as_ref(), 40, 5, &mut TuiCtx::default());
    let grey = Color::Rgb(0x55, 0x55, 0x55);
    assert_eq!(sym(&buf, 0, 0), "▀");
    assert_eq!(buf[(0, 0)].fg, grey, "row 0 = '#'");
    assert_eq!(buf[(0, 0)].bg, style_color("good"), "row 1 = 'O'");
    assert_eq!(buf[(1, 0)].fg, style_color("bad"), "highlight wins");
    assert_eq!(buf[(1, 0)].bg, grey);
    assert_eq!(buf[(0, 1)].fg, grey, "line 1 = rows 2/3");
    assert!(row(&buf, 4).contains("compact"));
    assert!(row(&buf, 4).contains("y 0-7/20"), "{:?}", row(&buf, 4));

    // A blank cell without a palette entry shows the terminal background (▄ / ' ').
    let s = state("grid", props.clone(), json!({"rows": [" #", "  ", "##"]}), Value::Null);
    let mut ctx = TuiCtx { compact: Some(true), ..Default::default() };
    let buf = render("grid", s.as_ref(), 4, 4, &mut ctx);
    assert_eq!(sym(&buf, 0, 0), " ");
    assert_eq!(sym(&buf, 1, 0), "▀");
    assert_eq!(buf[(1, 0)].bg, Color::Reset);
    assert_eq!(sym(&buf, 0, 1), "▀", "last odd row: top only");

    // An unmapped symbol disables automatic compact mode.
    let mut rows2 = rows.clone();
    rows2[5].replace_range(0..1, "x");
    let s = state("grid", props, json!({"rows": rows2}), Value::Null);
    assert!(!adv_viz_tui::kinds::grid_is_colorable(s.as_any().downcast_ref().unwrap()));
    let buf = render("grid", s.as_ref(), 40, 5, &mut TuiCtx::default());
    assert_eq!(sym(&buf, 0, 0), "#");
    assert!(!row(&buf, 4).contains("compact"));
    // ...unless forced.
    let buf = render("grid", s.as_ref(), 10, 5, &mut TuiCtx { compact: Some(true), ..Default::default() });
    assert_eq!(sym(&buf, 0, 0), "▀");
}

// ------------------------------------------------------------------ array

#[test]
fn array_boxes_pointers_highlights() {
    let s = state(
        "array",
        json!({}),
        json!({"items": [5, 10, 7]}),
        json!([
            {"op": "pointer", "name": "lo", "i": 0},
            {"op": "pointer", "name": "hi", "i": 2},
            {"op": "pointer", "name": "end", "i": 3},
            {"op": "highlight", "indices": [1], "style": "bad"}
        ]),
    );
    let buf = render("array", s.as_ref(), 30, 8, &mut TuiCtx::default());
    assert_eq!(row(&buf, 0).trim_end(), "┌─┐┌──┐┌─┐");
    assert_eq!(row(&buf, 1).trim_end(), "│5││10││7│");
    assert_eq!(row(&buf, 2).trim_end(), "└─┘└──┘└─┘");
    assert_eq!(row(&buf, 3).trim_end(), " 0  1   2");
    assert_eq!(row(&buf, 4).trim_end(), " ^lo    ^hi");
    assert_eq!(row(&buf, 5).trim_end(), "           ^end", "end slot, second row (would overlap ^hi)");
    assert_eq!(buf[(4, 1)].bg, style_color("bad"));
    assert_eq!(buf[(3, 0)].fg, style_color("bad"), "border tinted");
    assert_eq!(buf[(1, 1)].bg, Color::Reset);
    assert_eq!(buf[(1, 4)].fg, style_color("current"));
}

#[test]
fn array_wraps_into_bands() {
    let items: Vec<u32> = (0..10).collect();
    let s = state("array", json!({}), json!({"items": items}), json!([{"op": "pointer", "name": "p", "i": 7}]));
    // each box is 3 wide → 4 per 12-column band
    let buf = render("array", s.as_ref(), 12, 20, &mut TuiCtx::default());
    assert_eq!(row(&buf, 1), "│0││1││2││3│");
    assert_eq!(row(&buf, 6).trim_end(), "│4││5││6││7│", "band 2 after 4 lines + separator");
    assert_eq!(row(&buf, 9).trim_end(), "          ^p");
    // scrolling by lines
    let mut ctx = TuiCtx { scroll: (0, 5), ..Default::default() };
    let buf = render("array", s.as_ref(), 12, 3, &mut ctx);
    assert_eq!(row(&buf, 1), "│4││5││6││7│");
}

// ------------------------------------------------------------------ map / tree / graph

#[test]
fn map_table_with_highlights() {
    let s = state(
        "map",
        json!({}),
        json!({"entries": [["a", 1], ["bbb", "x y"]]}),
        json!([{"op": "highlight", "keys": ["bbb"], "style": "frontier"}]),
    );
    let buf = render("map", s.as_ref(), 20, 3, &mut TuiCtx::default());
    assert_eq!(row(&buf, 0).trim_end(), "a   │ 1");
    assert_eq!(row(&buf, 1).trim_end(), "bbb │ x y");
    assert_eq!(buf[(19, 1)].bg, style_color("frontier"), "full-width row highlight");
    assert_eq!(buf[(19, 0)].bg, Color::Reset);
}

#[test]
fn tree_connectors_highlights_scroll() {
    let s = state(
        "tree",
        json!({}),
        json!({"nodes": [
            {"id": "r", "label": "root"},
            {"id": "a", "label": "A", "parent": "r"},
            {"id": "c", "label": "C", "parent": "a"},
            {"id": "d", "label": "D", "parent": "a"},
            {"id": "b", "label": "B", "parent": "r"},
            {"id": "e", "label": "E", "parent": "b"}
        ]}),
        json!([{"op": "highlight", "ids": ["d"], "style": "path"}]),
    );
    let buf = render("tree", s.as_ref(), 12, 6, &mut TuiCtx::default());
    let lines: Vec<String> = (0..6).map(|y| row(&buf, y).trim_end().to_string()).collect();
    assert_eq!(lines, ["root", "├─ A", "│  ├─ C", "│  └─ D", "└─ B", "   └─ E"]);
    assert_eq!(buf[(6, 3)].bg, style_color("path"));
    let mut ctx = TuiCtx { scroll: (0, 9), ..Default::default() };
    let buf = render("tree", s.as_ref(), 12, 2, &mut ctx);
    assert_eq!(ctx.scroll.1, 4);
    assert_eq!(row(&buf, 0).trim_end(), "└─ B");
}

#[test]
fn graph_adjacency_list_and_plot() {
    let s = state(
        "graph",
        json!({"directed": true}),
        json!({"nodes": [{"id": "a"}, {"id": "b", "label": "Bee"}, {"id": "c"}],
               "edges": [{"from": "a", "to": "b"}, {"from": "a", "to": "c"}]}),
        json!([{"op": "highlight", "edges": [["a", "c"]], "style": "path"}]),
    );
    let buf = render("graph", s.as_ref(), 30, 3, &mut TuiCtx::default());
    assert_eq!(row(&buf, 0).trim_end(), "a → b, c");
    assert_eq!(row(&buf, 1).trim_end(), "b (Bee)");
    assert_eq!(buf[(7, 0)].fg, style_color("path"));

    let s = state(
        "graph",
        json!({}),
        json!({"nodes": [{"id": "a", "x": 0.0, "y": 0.0}, {"id": "b", "x": 10.0, "y": 10.0}],
               "edges": [{"from": "a", "to": "b"}]}),
        Value::Null,
    );
    let buf = render("graph", s.as_ref(), 50, 10, &mut TuiCtx::default());
    assert!(row(&buf, 0).starts_with("a — b    "), "undirected list");
    assert_eq!(sym(&buf, 19, 0), "│", "divider");
    let plot: String = (0..10).map(|y| row(&buf, y)[..].chars().skip(20).collect::<String>()).collect();
    assert!(plot.contains('a') && plot.contains('b'), "{plot}");
    assert!(plot.chars().any(|c| ('\u{2801}'..='\u{28ff}').contains(&c)), "braille edge: {plot}");
}

// ------------------------------------------------------------------ code

fn code_state(pc: usize) -> Box<dyn ViewState> {
    let lines: Vec<String> = (0..100).map(|i| format!("op{i}")).collect();
    state(
        "code",
        json!({}),
        json!({"lines": lines, "pc": pc}),
        json!([
            {"op": "highlight", "lines": [51], "style": "visited"},
            {"op": "annotate", "line": 50, "text": "a=1"}
        ]),
    )
}

#[test]
fn code_pc_marker_annotations_autoscroll() {
    let s = code_state(50);
    let mut ctx = TuiCtx::default();
    let buf = render("code", s.as_ref(), 30, 10, &mut ctx);
    // pc re-centred a third of the way down: 50 - 10/3 = 47
    assert_eq!(ctx.scroll, (0, 47));
    assert_eq!(ctx.auto_scroll, Some((0, 47)));
    assert_eq!(row(&buf, 3), "▶ 50 op50                │ a=1");
    assert_eq!(buf[(0, 3)].fg, style_color("current"));
    assert_eq!(row(&buf, 4).trim_end(), "  51 op51");
    assert_eq!(buf[(20, 4)].bg, style_color("visited"));

    // pc moves inside the comfortable band: no scroll.
    let s = code_state(53);
    render("code", s.as_ref(), 30, 10, &mut ctx);
    assert_eq!(ctx.scroll.1, 47);
    // pc leaves the band: follows.
    let s = code_state(80);
    let buf = render("code", s.as_ref(), 30, 10, &mut ctx);
    assert_eq!(ctx.scroll.1, 77);
    assert!(row(&buf, 3).starts_with("▶ 80"));

    // The user scrolls: following stops.
    ctx.scroll.1 = 0;
    let s = code_state(90);
    let buf = render("code", s.as_ref(), 30, 10, &mut ctx);
    assert_eq!(ctx.scroll.1, 0);
    assert!(row(&buf, 0).starts_with("   0 op0"));
    // Resume following.
    ctx.auto_scroll = None;
    render("code", s.as_ref(), 30, 10, &mut ctx);
    assert_eq!(ctx.scroll.1, 87);
    assert_eq!(follow_offset(0, 0, 10), 0);
    assert_eq!(follow_offset(9, 0, 10), 6);
}

// ------------------------------------------------------------------ memory / series / text

#[test]
fn memory_dump_pointers() {
    let s = state(
        "memory",
        json!({"radix": 16, "width": 4}),
        json!({"cells": [1, 2, 255, 4, 5, 6], "base": 16}),
        json!([
            {"op": "pointer", "name": "ip", "addr": 18},
            {"op": "highlight", "addrs": [21], "style": "good"}
        ]),
    );
    let buf = render("memory", s.as_ref(), 40, 3, &mut TuiCtx::default());
    assert_eq!(row(&buf, 0).trim_end(), "10:  1  2 ff  4  ◀ ip");
    assert_eq!(row(&buf, 1).trim_end(), "14:  5  6");
    assert_eq!(buf[(10, 0)].fg, style_color("current"));
    assert_eq!(buf[(8, 1)].bg, style_color("good"));
}

#[test]
fn series_chart_and_sparklines() {
    let s = state("series", json!({}), json!({"series": {"cost": [1.0, 5.0, 3.0, 9.0]}}), Value::Null);
    let buf = render("series", s.as_ref(), 40, 12, &mut TuiCtx::default());
    let all: String = (0..12).map(|y| row(&buf, y)).collect();
    assert!(all.contains("cost"), "legend");
    assert!(all.contains('9') && all.contains('1'), "y labels");
    let buf = render("series", s.as_ref(), 20, 2, &mut TuiCtx::default());
    let r0 = row(&buf, 0);
    assert!(r0.starts_with("cost"));
    assert!(r0.contains('█'), "{r0}");
    assert_eq!(downsample(&(0..1000).map(f64::from).collect::<Vec<_>>(), 100).len(), 100);
}

#[test]
fn text_wraps_and_scrolls() {
    let s = state("text", json!({}), json!({"text": "hello brave new world\nsecond"}), Value::Null);
    let buf = render("text", s.as_ref(), 11, 4, &mut TuiCtx::default());
    assert_eq!(row(&buf, 0), "hello brave");
    assert_eq!(row(&buf, 1), "new world  ");
    assert_eq!(row(&buf, 2), "second     ");
    let mut ctx = TuiCtx { scroll: (0, 50), ..Default::default() };
    let buf = render("text", s.as_ref(), 11, 2, &mut ctx);
    assert_eq!(ctx.scroll.1, 1);
    assert_eq!(row(&buf, 1), "second     ");
    assert_eq!(util::wrap("abcdef", 4), ["abcd", "ef"]);
}

// ------------------------------------------------------------------ views, fallback, scenes

fn msg_view(id: &str, kind: &str, title: Option<&str>) -> Message {
    Message::View { id: id.into(), kind: kind.into(), title: title.map(Into::into), props: json!({}) }
}

#[test]
fn render_view_border_title_focus_and_fallback() {
    let reg = KindRegistry::builtin();
    let mut scene = Scene::default();
    scene.apply(&reg, &msg_view("t", "text", Some("Notes"))).unwrap();
    scene.apply(&reg, &Message::Snapshot { id: "t".into(), data: json!({"text": "hi"}) }).unwrap();
    scene.apply(&reg, &msg_view("x", "mystery", None)).unwrap();
    scene.apply(&reg, &Message::Snapshot { id: "x".into(), data: json!({"a": 1, "b": [true]}) }).unwrap();
    let tui = TuiRegistry::builtin();

    let area = Rect::new(0, 0, 20, 4);
    let mut buf = Buffer::empty(area);
    let mut ctx = TuiCtx { focused: true, ..Default::default() };
    tui.render_view(scene.view("t").unwrap(), area, &mut buf, &mut ctx);
    assert_eq!(row(&buf, 0), "┌ Notes · text ────┐");
    assert_eq!(row(&buf, 1), "│hi                │");
    assert_eq!(buf[(0, 0)].fg, FOCUS_COLOR);
    let mut buf = Buffer::empty(area);
    tui.render_view(scene.view("t").unwrap(), area, &mut buf, &mut TuiCtx::default());
    assert_eq!(buf[(0, 0)].fg, Color::DarkGray);

    let area = Rect::new(0, 0, 24, 8);
    let mut buf = Buffer::empty(area);
    tui.render_view(scene.view("x").unwrap(), area, &mut buf, &mut TuiCtx::default());
    assert_eq!(row(&buf, 0), "┌ x · mystery ─────────┐");
    assert_eq!(row(&buf, 1), "│{                     │");
    assert_eq!(row(&buf, 2), "│  \"a\": 1,             │");
    assert_eq!(row(&buf, 3), "│  \"b\": [              │");

    // render_fallback scrolls
    let mut buf = Buffer::empty(Rect::new(0, 0, 6, 2));
    let mut ctx = TuiCtx { scroll: (2, 1), ..Default::default() };
    render_fallback(scene.view("x").unwrap(), buf.area, &mut buf, &mut ctx);
    assert_eq!(row(&buf, 0), "\"a\": 1");
    assert_eq!(ctx.scroll, (2, 1));
    let mut ctx = TuiCtx { scroll: (99, 99), ..Default::default() };
    render_fallback(scene.view("x").unwrap(), buf.area, &mut buf, &mut ctx);
    assert_eq!(ctx.scroll, (3, 4), "clamped to 6 lines / 9 columns");
}

#[test]
fn split_area_weights() {
    let a = Rect::new(0, 0, 90, 10);
    let w = |r: Vec<Rect>| r.iter().map(|r| r.width).collect::<Vec<_>>();
    assert_eq!(w(split_area(a, SplitDir::Horizontal, 3, &[])), [30, 30, 30]);
    assert_eq!(w(split_area(a, SplitDir::Horizontal, 2, &[2.0, 1.0])), [60, 30]);
    assert_eq!(w(split_area(a, SplitDir::Horizontal, 2, &[0.66, 0.33])), [60, 30]);
    // missing weight = mean of given (1.5)
    assert_eq!(w(split_area(a, SplitDir::Horizontal, 3, &[2.0, 1.0])), [40, 20, 30]);
    assert_eq!(w(split_area(a, SplitDir::Horizontal, 2, &[0.0, 0.0])), [45, 45]);
    assert_eq!(w(split_area(a, SplitDir::Horizontal, 2, &[f32::NAN, 1.0])), [45, 45]);
    let r = split_area(Rect::new(5, 3, 10, 10), SplitDir::Vertical, 3, &[]);
    assert_eq!(r.iter().map(|r| (r.y, r.height)).collect::<Vec<_>>(), [(3, 4), (7, 3), (10, 3)]);
    assert_eq!(r.iter().map(|r| r.height).sum::<u16>(), 10);
}

#[test]
fn render_scene_layout_values_and_placeholder() {
    let reg = KindRegistry::builtin();
    let mut scene = Scene::default();
    for id in ["a", "b"] {
        scene.apply(&reg, &msg_view(id, "text", None)).unwrap();
        scene.apply(&reg, &Message::Snapshot { id: id.into(), data: json!({"text": id}) }).unwrap();
    }
    scene
        .apply(
            &reg,
            &Message::Layout {
                root: LayoutNode::Split {
                    split: SplitDir::Horizontal,
                    children: vec![
                        LayoutNode::View { view: "a".into() },
                        LayoutNode::Split {
                            split: SplitDir::Vertical,
                            children: vec![
                                LayoutNode::View { view: "b".into() },
                                LayoutNode::View { view: "zz".into() },
                            ],
                            weights: vec![],
                        },
                    ],
                    weights: vec![3.0, 1.0],
                },
            },
        )
        .unwrap();
    let tui = TuiRegistry::builtin();
    let area = Rect::new(0, 0, 80, 12);
    let mut buf = Buffer::empty(area);
    let mut ctxs = BTreeMap::new();
    tui.render_scene(&scene, area, &mut buf, &mut ctxs);
    assert_eq!(sym(&buf, 0, 0), "┌");
    assert_eq!(sym(&buf, 59, 0), "┐", "a gets 3/4 = 60 columns");
    assert_eq!(sym(&buf, 60, 0), "┌");
    assert_eq!(sym(&buf, 60, 6), "┌", "b and zz split 6/6 vertically");
    assert!(row(&buf, 7).contains("unknown view \"zz\""), "{}", row(&buf, 7));
    assert_eq!(ctxs.keys().collect::<Vec<_>>(), ["a", "b"]);

    // values bar takes the top line
    scene.apply(&reg, &Message::Value { name: "answer".into(), value: json!(42) }).unwrap();
    scene.apply(&reg, &Message::Progress { done: 5, total: Some(10), label: Some("scan".into()) }).unwrap();
    let mut buf = Buffer::empty(area);
    tui.render_scene(&scene, area, &mut buf, &mut ctxs);
    let r0 = row(&buf, 0);
    assert!(r0.starts_with("answer 42"), "{r0}");
    assert!(r0.ends_with("scan 5/10 ▕█████░░░░░▏ 50%"), "{r0}");
    assert_eq!(sym(&buf, 0, 1), "┌");

    // no layout: views stacked vertically
    scene.layout = None;
    let mut buf = Buffer::empty(area);
    tui.render_scene(&scene, area, &mut buf, &mut ctxs);
    assert_eq!(sym(&buf, 0, 1), "┌");
    assert_eq!(sym(&buf, 0, 7), "┌", "11 lines split 6/5");
}

#[test]
fn timeline_bar() {
    let area = Rect::new(0, 0, 30, 1);
    let mut buf = Buffer::empty(area);
    let labels = [(0, "start"), (5, "phase 2")];
    TimelineBar { len: 10, current: 6, playing: true, labels: &labels }.render(area, &mut buf);
    let r = row(&buf, 0);
    assert!(r.starts_with("▶ 7/10 "), "{r}");
    assert!(r.contains('●'));
    assert!(r.trim_end().ends_with("phase 2"), "{r}");
    let mut buf = Buffer::empty(area);
    TimelineBar { len: 0, ..Default::default() }.render(area, &mut buf);
    assert!(row(&buf, 0).starts_with("⏸ no frames"));
}

// ------------------------------------------------------------------ perf

#[test]
#[ignore]
fn perf_grid_1000x1000_viewport() {
    let rows: Vec<String> = (0..1000)
        .map(|y| (0..1000).map(|x: usize| if (x * 7 + y * 13).is_multiple_of(5) { '#' } else { '.' }).collect())
        .collect();
    let cells: Vec<[i64; 2]> = (0..1000).map(|i| [i, i]).collect();
    for props in [json!({"palette": {"#": "#555555", ".": "dim"}}), json!({})] {
        let s = state(
            "grid",
            props.clone(),
            json!({"rows": rows}),
            json!([{"op": "highlight", "cells": cells, "style": "path"}, {"op": "marker", "x": 500, "y": 500, "label": "@"}]),
        );
        let area = Rect::new(0, 0, 200, 60);
        let mut buf = Buffer::empty(area);
        let reg = TuiRegistry::builtin();
        let r = reg.get("grid").unwrap();
        let mut ctx = TuiCtx { scroll: (450, 450), ..Default::default() };
        let n = 200;
        let t = std::time::Instant::now();
        for _ in 0..n {
            r.render(s.as_ref(), area, &mut buf, &mut ctx);
        }
        let per = t.elapsed() / n;
        println!("grid 1000x1000 props={props} viewport 200x60: {per:?}/frame");
        assert!(per.as_millis() < 5, "{per:?}");
    }
}
