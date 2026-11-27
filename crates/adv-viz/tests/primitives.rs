//! Every op of every built-in primitive, including errors.

use adv_viz::primitives::*;
use adv_viz::{KindRegistry, ViewState, VizError};
use serde_json::{Value, json};

fn init(kind: &str, props: Value) -> Box<dyn ViewState> {
    KindRegistry::builtin().get(kind).expect("kind").init(&props).expect("init")
}

fn patch(s: &mut Box<dyn ViewState>, ops: Value) -> Result<(), VizError> {
    s.apply_patch(ops.as_array().expect("ops array"))
}

fn as_<T: 'static>(s: &dyn ViewState) -> &T {
    s.as_any().downcast_ref::<T>().expect("type")
}

fn is_bad(r: Result<(), VizError>) -> bool {
    matches!(r, Err(VizError::BadData { .. }))
}

#[test]
fn registry_has_all_builtins() {
    let r = KindRegistry::builtin();
    let names: Vec<&str> = r.names().collect();
    for k in adv_protocol::views::kinds::ALL {
        assert!(names.contains(k), "{k} missing");
        let s = r.get(k).unwrap().init(&Value::Null).unwrap();
        assert_eq!(s.kind(), *k);
        assert!(state_to_json(s.as_ref()).is_some());
        assert!(s.approx_bytes() > 0);
    }
}

// ------------------------------------------------------------------ text

#[test]
fn text_ops() {
    let mut s = init("text", Value::Null);
    s.apply_snapshot(&json!({"text": "a"})).unwrap();
    patch(&mut s, json!([{"op":"append","text":"b\nc"}])).unwrap();
    assert_eq!(as_::<TextState>(s.as_ref()).text(), "ab\nc");
    assert_eq!(as_::<TextState>(s.as_ref()).lines().count(), 2);
    patch(&mut s, json!([{"op":"set","text":"z"}])).unwrap();
    assert_eq!(as_::<TextState>(s.as_ref()).text(), "z");
    assert!(is_bad(patch(&mut s, json!([{"op":"nope"}]))));
    assert!(is_bad(s.apply_snapshot(&json!({"txt": 1}))));
    assert_eq!(as_::<TextState>(s.as_ref()).text(), "z");
}

// ------------------------------------------------------------------ grid

fn g(s: &dyn ViewState) -> &GridState {
    as_::<GridState>(s)
}

#[test]
fn grid_snapshot_rows_and_cells() {
    let mut s = init("grid", json!({"palette": {"#": "#555555"}, "cell_width": 2}));
    s.apply_snapshot(&json!({"rows": ["#..", "é#"]})).unwrap();
    let gs = g(s.as_ref());
    assert_eq!((gs.width(), gs.height()), (3, 2));
    assert_eq!(gs.get(0, 0), "#");
    assert_eq!(gs.get(0, 1), "é");
    assert_eq!(gs.get(2, 1), " "); // padded
    assert_eq!(gs.get(5, 5), "");
    assert_eq!(gs.try_get(-1, 0), None);
    assert_eq!(gs.get_char(1, 0), Some('.'));
    assert_eq!(gs.to_rows(), vec!["#..".to_string(), "é# ".to_string()]);
    assert_eq!(gs.palette_style("#"), Some("#555555"));
    assert_eq!(gs.symbol_style(gs.cell_id(0, 0).unwrap()), Some("#555555"));
    assert_eq!(gs.cell_width(), 2);
    assert_eq!(gs.symbol(BLANK), " ");
    assert_eq!(gs.row_ids(1).len(), 3);
    assert!(gs.row_ids(9).is_empty());

    s.apply_snapshot(&json!({"cells": [["10", "2"], ["3"]]})).unwrap();
    let gs = g(s.as_ref());
    assert_eq!((gs.width(), gs.height()), (2, 2));
    assert_eq!(gs.get(0, 0), "10");
    assert_eq!(gs.get_char(0, 0), None);
    assert_eq!(gs.get(1, 1), " ");
    assert_eq!(gs.row_string(0), "102");

    // both / neither / bad
    assert!(is_bad(s.apply_snapshot(&json!({"rows": ["a"], "cells": [["a"]]}))));
    assert!(is_bad(s.apply_snapshot(&json!({}))));
    assert!(is_bad(s.apply_snapshot(&json!({"rows": 3}))));
    assert_eq!(g(s.as_ref()).get(0, 0), "10", "unchanged after bad snapshot");
}

#[test]
fn grid_bad_props() {
    let r = KindRegistry::builtin();
    assert!(matches!(r.get("grid").unwrap().init(&json!({"cell_width": "x"})), Err(VizError::BadData { .. })));
}

#[test]
fn grid_set_ops_and_bounds() {
    let mut s = init("grid", Value::Null);
    s.apply_snapshot(&json!({"rows": ["...", "..."]})).unwrap();
    patch(&mut s, json!([{"op":"set","x":1,"y":1,"v":"#"}])).unwrap();
    assert_eq!(g(s.as_ref()).get(1, 1), "#");
    assert!(is_bad(patch(&mut s, json!([{"op":"set","x":3,"y":0,"v":"#"}]))));
    assert!(is_bad(patch(&mut s, json!([{"op":"set","x":-1,"y":0,"v":"#"}]))));
    // set_many is atomic: one OOB entry → nothing applied
    assert!(is_bad(patch(&mut s, json!([{"op":"set_many","cells":[[0,0,"A"],[9,9,"B"]]}]))));
    assert_eq!(g(s.as_ref()).get(0, 0), ".");
    patch(&mut s, json!([{"op":"set_many","cells":[[0,0,"A"],[2,1,"long"]]}])).unwrap();
    assert_eq!(g(s.as_ref()).get(0, 0), "A");
    assert_eq!(g(s.as_ref()).get(2, 1), "long");
    // a bad op in the middle doesn't block later ones
    let r = patch(
        &mut s,
        json!([{"op":"set","x":0,"y":0,"v":"1"},{"op":"set","x":7,"y":0,"v":"2"},{"op":"set","x":1,"y":0,"v":"3"}]),
    );
    match r {
        Err(VizError::BadData { kind, message }) => {
            assert_eq!(kind, "grid");
            assert!(message.contains("op #1"), "{message}");
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(g(s.as_ref()).to_rows()[0], "13.");
    patch(&mut s, json!([{"op":"fill","v":"~"}])).unwrap();
    assert_eq!(g(s.as_ref()).to_rows(), vec!["~~~", "~~~"]);
    assert!(is_bad(patch(&mut s, json!([{"op":"set","x":0}]))));
}

#[test]
fn grid_resize() {
    let mut s = init("grid", Value::Null);
    assert_eq!(g(s.as_ref()).width(), 0);
    s.apply_snapshot(&json!({"rows": ["ab", "cd"]})).unwrap();
    patch(&mut s, json!([{"op":"resize","width":3,"height":3,"fill":"."}])).unwrap();
    assert_eq!(g(s.as_ref()).to_rows(), vec!["ab.", "cd.", "..."]);
    patch(&mut s, json!([{"op":"resize","width":1,"height":2}])).unwrap();
    assert_eq!(g(s.as_ref()).to_rows(), vec!["a", "c"]);
    patch(&mut s, json!([{"op":"resize","width":2,"height":1}])).unwrap();
    assert_eq!(g(s.as_ref()).to_rows(), vec!["a "]);
    assert!(is_bad(patch(&mut s, json!([{"op":"resize","width":1_000_000,"height":1_000_000}]))));
    assert_eq!(g(s.as_ref()).width(), 2);
}

#[test]
fn grid_highlights_and_markers() {
    let mut s = init("grid", Value::Null);
    s.apply_snapshot(&json!({"rows": ["....", "...."]})).unwrap();
    patch(
        &mut s,
        json!([
            {"op":"highlight","cells":[[0,0],[1,0]],"style":"visited"},
            {"op":"highlight","cells":[[1,0]],"style":"current"},
        ]),
    )
    .unwrap();
    let gs = g(s.as_ref());
    assert_eq!(gs.highlight_of(0, 0), Some("visited"));
    assert_eq!(gs.highlight_of(1, 0), Some("current"));
    assert_eq!(gs.highlight_of(2, 0), None);
    assert_eq!(gs.highlights().styles_of(&(1, 0)), vec!["current", "visited"]);
    // re-adding to an older style makes it most recent
    patch(&mut s, json!([{"op":"highlight","cells":[[1,0]],"style":"visited"}])).unwrap();
    assert_eq!(g(s.as_ref()).highlight_of(1, 0), Some("visited"));
    patch(&mut s, json!([{"op":"clear_highlight","style":"visited"}])).unwrap();
    assert_eq!(g(s.as_ref()).highlight_of(1, 0), Some("current"));
    assert_eq!(g(s.as_ref()).highlight_of(0, 0), None);
    patch(&mut s, json!([{"op":"clear_highlight"}])).unwrap();
    assert!(g(s.as_ref()).highlights().is_empty());

    patch(
        &mut s,
        json!([
            {"op":"marker","x":1,"y":1,"label":"^","style":"current"},
            {"op":"marker","x":2,"y":0,"label":"A"},
            {"op":"marker","x":1,"y":1,"label":">"},
        ]),
    )
    .unwrap();
    let gs = g(s.as_ref());
    assert_eq!(gs.markers().count(), 2);
    assert_eq!(gs.marker_at(1, 1).unwrap().label, ">");
    assert_eq!(gs.marker_at(1, 1).unwrap().style, None);
    patch(&mut s, json!([{"op":"clear_markers"}])).unwrap();
    assert_eq!(g(s.as_ref()).markers().count(), 0);

    // a snapshot clears highlights & markers
    patch(&mut s, json!([{"op":"highlight","cells":[[0,0]],"style":"path"},{"op":"marker","x":0,"y":0,"label":"x"}]))
        .unwrap();
    s.apply_snapshot(&json!({"rows": ["."]})).unwrap();
    assert!(g(s.as_ref()).highlights().is_empty());
    assert_eq!(g(s.as_ref()).markers().count(), 0);
}

#[test]
fn grid_symbol_table_compacts() {
    let mut s = init("grid", Value::Null);
    s.apply_snapshot(&json!({"rows": ["..", ".."]})).unwrap();
    for i in 0..10_000 {
        patch(&mut s, json!([{"op":"set","x":i % 2,"y":0,"v":i.to_string()}])).unwrap();
    }
    let gs = g(s.as_ref());
    assert!(gs.symbols().len() < 2000, "symbols {}", gs.symbols().len());
    assert_eq!(gs.get(0, 0), "9998");
    assert_eq!(gs.get(1, 0), "9999");
    assert_eq!(gs.get(0, 1), ".");
}

// ------------------------------------------------------------------ array

fn a(s: &dyn ViewState) -> &ArrayState {
    as_::<ArrayState>(s)
}

#[test]
fn array_ops() {
    let mut s = init("array", Value::Null);
    s.apply_snapshot(&json!({"items": [3, 1, "x"]})).unwrap();
    patch(
        &mut s,
        json!([
            {"op":"set","i":0,"v":5},
            {"op":"push","v":9},
            {"op":"insert","i":1,"v":7},
            {"op":"swap","i":0,"j":4},
        ]),
    )
    .unwrap();
    assert_eq!(a(s.as_ref()).items(), &[json!(9), json!(7), json!(1), json!("x"), json!(5)]);
    patch(&mut s, json!([{"op":"remove","i":1},{"op":"pop"}])).unwrap();
    assert_eq!(a(s.as_ref()).items(), &[json!(9), json!(1), json!("x")]);
    assert_eq!(a(s.as_ref()).item_text(2).unwrap(), "x");
    assert_eq!(a(s.as_ref()).len(), 3);

    assert!(is_bad(patch(&mut s, json!([{"op":"set","i":3,"v":0}]))));
    assert!(is_bad(patch(&mut s, json!([{"op":"insert","i":4,"v":0}]))));
    assert!(is_bad(patch(&mut s, json!([{"op":"remove","i":3}]))));
    assert!(is_bad(patch(&mut s, json!([{"op":"swap","i":0,"j":3}]))));
    patch(&mut s, json!([{"op":"insert","i":3,"v":0}])).unwrap(); // at end is fine
    assert_eq!(a(s.as_ref()).len(), 4);

    patch(
        &mut s,
        json!([
            {"op":"pointer","name":"lo","i":0},
            {"op":"pointer","name":"hi","i":3},
            {"op":"pointer","name":"mid","i":0},
            {"op":"highlight","indices":[0,1],"style":"good"},
        ]),
    )
    .unwrap();
    let st = a(s.as_ref());
    assert_eq!(st.pointer("hi"), Some(3));
    assert_eq!(st.pointers_at(0), vec!["lo", "mid"]);
    assert_eq!(st.pointers().count(), 3);
    assert_eq!(st.highlight_of(1), Some("good"));
    patch(&mut s, json!([{"op":"pointer","name":"lo","i":null},{"op":"clear_highlight","style":"good"}])).unwrap();
    assert_eq!(a(s.as_ref()).pointer("lo"), None);
    assert_eq!(a(s.as_ref()).highlight_of(1), None);

    let mut e = init("array", Value::Null);
    assert!(is_bad(patch(&mut e, json!([{"op":"pop"}]))));
    assert!(is_bad(e.apply_snapshot(&json!({"items": 1}))));

    s.apply_snapshot(&json!({"items": []})).unwrap();
    assert_eq!(a(s.as_ref()).pointers().count(), 0);
}

// ------------------------------------------------------------------ map

fn m(s: &dyn ViewState) -> &MapState {
    as_::<MapState>(s)
}

#[test]
fn map_ops_insertion_order() {
    let mut s = init("map", Value::Null);
    s.apply_snapshot(&json!({"entries": [["b", 1], ["a", 2]]})).unwrap();
    patch(&mut s, json!([{"op":"set","k":"c","v":3},{"op":"set","k":"b","v":10}])).unwrap();
    let keys: Vec<&str> = m(s.as_ref()).entries().map(|(k, _)| k).collect();
    assert_eq!(keys, vec!["b", "a", "c"]);
    assert_eq!(m(s.as_ref()).get("b"), Some(&json!(10)));
    patch(&mut s, json!([{"op":"del","k":"b"}])).unwrap();
    assert_eq!(m(s.as_ref()).entries().map(|(k, _)| k).collect::<Vec<_>>(), vec!["a", "c"]);
    assert!(is_bad(patch(&mut s, json!([{"op":"del","k":"zz"}]))));
    patch(&mut s, json!([{"op":"highlight","keys":["a"],"style":"current"}])).unwrap();
    assert_eq!(m(s.as_ref()).highlight_of("a"), Some("current"));
    patch(&mut s, json!([{"op":"clear_highlight"}])).unwrap();
    assert_eq!(m(s.as_ref()).highlight_of("a"), None);
    patch(&mut s, json!([{"op":"clear"}])).unwrap();
    assert!(m(s.as_ref()).is_empty());
    assert!(is_bad(s.apply_snapshot(&json!({"entries": [[1, 2]]}))));
}

#[test]
fn map_sorted() {
    let mut s = init("map", json!({"sorted": true}));
    s.apply_snapshot(&json!({"entries": [["m", 1], ["c", 2]]})).unwrap();
    patch(&mut s, json!([{"op":"set","k":"z","v":0},{"op":"set","k":"a","v":0},{"op":"set","k":"m","v":5}])).unwrap();
    let keys: Vec<&str> = m(s.as_ref()).entries().map(|(k, _)| k).collect();
    assert_eq!(keys, vec!["a", "c", "m", "z"]);
    assert!(m(s.as_ref()).is_sorted());
}

// ------------------------------------------------------------------ tree

fn t(s: &dyn ViewState) -> &TreeState {
    as_::<TreeState>(s)
}

#[test]
fn tree_ops() {
    let mut s = init("tree", Value::Null);
    // child listed before parent is fine in a snapshot
    s.apply_snapshot(&json!({"nodes": [
        {"id":"b","label":"B","parent":"a"},
        {"id":"a","label":"A"},
        {"id":"c","label":"C","parent":"a"},
    ]}))
    .unwrap();
    assert_eq!(t(s.as_ref()).roots(), &["a".to_string()]);
    assert_eq!(t(s.as_ref()).children("a"), &["b".to_string(), "c".to_string()]);
    patch(
        &mut s,
        json!([
            {"op":"add_node","id":"d","label":"D","parent":"b"},
            {"op":"add_node","id":"r2","label":"R2"},
            {"op":"set_label","id":"c","label":"C!"},
        ]),
    )
    .unwrap();
    let ts = t(s.as_ref());
    assert_eq!(ts.label("c"), Some("C!"));
    assert_eq!(ts.parent("d"), Some("b"));
    assert_eq!(ts.depth("d"), Some(2));
    assert_eq!(ts.roots().len(), 2);
    let walk: Vec<(usize, &str)> = ts.walk().into_iter().map(|(d, n)| (d, n.id.as_str())).collect();
    assert_eq!(walk, vec![(0, "a"), (1, "b"), (2, "d"), (1, "c"), (0, "r2")]);

    assert!(is_bad(patch(&mut s, json!([{"op":"add_node","id":"a","label":"dup"}]))));
    assert!(is_bad(patch(&mut s, json!([{"op":"add_node","id":"x","label":"x","parent":"nope"}]))));
    assert!(!t(s.as_ref()).contains("x"));
    assert!(is_bad(patch(&mut s, json!([{"op":"set_label","id":"nope","label":"x"}]))));
    assert!(is_bad(patch(&mut s, json!([{"op":"remove","id":"nope"}]))));

    patch(&mut s, json!([{"op":"highlight","ids":["d"],"style":"path"}])).unwrap();
    assert_eq!(t(s.as_ref()).highlight_of("d"), Some("path"));
    patch(&mut s, json!([{"op":"clear_highlight","style":"path"}])).unwrap();
    assert_eq!(t(s.as_ref()).highlight_of("d"), None);

    patch(&mut s, json!([{"op":"remove","id":"b"}])).unwrap();
    let ts = t(s.as_ref());
    assert_eq!(ts.len(), 3);
    assert!(!ts.contains("d"));
    assert_eq!(ts.children("a"), &["c".to_string()]);
    patch(&mut s, json!([{"op":"remove","id":"r2"}])).unwrap();
    assert_eq!(t(s.as_ref()).roots(), &["a".to_string()]);

    assert!(is_bad(s.apply_snapshot(&json!({"nodes": [{"id":"x","label":"x","parent":"y"}]}))));
    assert!(is_bad(s.apply_snapshot(&json!({"nodes": [
        {"id":"x","label":"x","parent":"y"}, {"id":"y","label":"y","parent":"x"}
    ]}))));
    assert!(is_bad(s.apply_snapshot(&json!({"nodes": [{"id":"x","label":"x"}, {"id":"x","label":"x"}]}))));
    assert_eq!(t(s.as_ref()).len(), 2, "unchanged after bad snapshots");
}

// ------------------------------------------------------------------ graph

fn gr(s: &dyn ViewState) -> &GraphState {
    as_::<GraphState>(s)
}

#[test]
fn graph_directed_ops() {
    let mut s = init("graph", json!({"directed": true}));
    s.apply_snapshot(&json!({
        "nodes": [{"id":"a","label":"A","x":1.0,"y":2.0},{"id":"b"}],
        "edges": [{"from":"a","to":"b","label":"1"}, {"from":"b","to":"c"}]
    }))
    .unwrap();
    let gs = gr(s.as_ref());
    assert!(gs.is_directed());
    assert_eq!(gs.node_count(), 3, "c auto-created");
    assert_eq!(gs.node("a").unwrap().x, Some(1.0));
    assert_eq!(gs.node("b").unwrap().display_label(), "b");
    assert_eq!(gs.successors("a").collect::<Vec<_>>(), vec!["b"]);
    assert_eq!(gs.predecessors("b").collect::<Vec<_>>(), vec!["a"]);
    assert_eq!(gs.neighbors("b"), vec!["c"]);
    assert!(gs.edge("b", "a").is_none());
    assert_eq!(gs.edge("a", "b").unwrap().label.as_deref(), Some("1"));
    assert_eq!(gs.node_index("c"), Some(2));

    patch(
        &mut s,
        json!([
            {"op":"add_edge","edge":{"from":"a","to":"b","label":"2"}},
            {"op":"add_node","node":{"id":"a","label":"AA"}},
            {"op":"set_label","id":"b","label":"BB"},
            {"op":"highlight","nodes":["a"],"edges":[["a","b"]],"style":"path"},
        ]),
    )
    .unwrap();
    let gs = gr(s.as_ref());
    assert_eq!(gs.edge_count(), 2);
    assert_eq!(gs.edge("a", "b").unwrap().label.as_deref(), Some("2"));
    assert_eq!(gs.node("a").unwrap().display_label(), "AA");
    assert_eq!(gs.node("b").unwrap().label.as_deref(), Some("BB"));
    assert_eq!(gs.node_highlight_of("a"), Some("path"));
    assert_eq!(gs.edge_highlight_of("a", "b"), Some("path"));
    assert_eq!(gs.edge_highlight_of("b", "a"), None);

    assert!(is_bad(patch(&mut s, json!([{"op":"remove_edge","from":"b","to":"a"}]))));
    assert!(is_bad(patch(&mut s, json!([{"op":"remove_node","id":"zz"}]))));
    assert!(is_bad(patch(&mut s, json!([{"op":"set_label","id":"zz","label":"x"}]))));

    patch(&mut s, json!([{"op":"remove_node","id":"b"}])).unwrap();
    let gs = gr(s.as_ref());
    assert_eq!(gs.edge_count(), 0);
    assert_eq!(gs.successors("a").count(), 0);
    assert_eq!(gs.predecessors("c").count(), 0);
    patch(&mut s, json!([{"op":"clear_highlight"}])).unwrap();
    assert_eq!(gr(s.as_ref()).node_highlight_of("a"), None);
    assert!(is_bad(s.apply_snapshot(&json!({"nodes": []}))));
}

#[test]
fn graph_undirected() {
    let mut s = init("graph", Value::Null);
    patch(
        &mut s,
        json!([
            {"op":"add_edge","edge":{"from":"a","to":"b"}},
            {"op":"add_edge","edge":{"from":"b","to":"a","label":"same"}},
            {"op":"add_edge","edge":{"from":"c","to":"a"}},
            {"op":"highlight","edges":[["b","a"]],"style":"good"},
        ]),
    )
    .unwrap();
    let gs = gr(s.as_ref());
    assert_eq!(gs.edge_count(), 2);
    assert_eq!(gs.edge("b", "a").unwrap().label.as_deref(), Some("same"));
    assert_eq!(gs.neighbors("a"), vec!["b", "c"]);
    assert_eq!(gs.edge_highlight_of("a", "b"), Some("good"));
    assert_eq!(gs.edge_highlight_of("b", "a"), Some("good"));
    patch(&mut s, json!([{"op":"remove_edge","from":"b","to":"a"}])).unwrap();
    assert_eq!(gr(s.as_ref()).neighbors("a"), vec!["c"]);
}

// ------------------------------------------------------------------ code

fn c(s: &dyn ViewState) -> &CodeState {
    as_::<CodeState>(s)
}

#[test]
fn code_ops() {
    let mut s = init("code", Value::Null);
    s.apply_snapshot(&json!({"lines": ["inc a", "jnz a 2", "hlt"], "pc": 0})).unwrap();
    assert_eq!(c(s.as_ref()).pc(), Some(0));
    patch(
        &mut s,
        json!([
            {"op":"pc","line":1},
            {"op":"annotate","line":1,"text":"a=1"},
            {"op":"annotate","line":2,"text":"end"},
            {"op":"highlight","lines":[2],"style":"bad"},
            {"op":"edit_line","line":0,"text":"dec a"},
        ]),
    )
    .unwrap();
    let cs = c(s.as_ref());
    assert_eq!(cs.pc(), Some(1));
    assert_eq!(cs.annotation(1), Some("a=1"));
    assert_eq!(cs.line(0), Some("dec a"));
    assert_eq!(cs.highlight_of(2), Some("bad"));

    patch(&mut s, json!([{"op":"insert_line","line":1,"text":"nop"}])).unwrap();
    let cs = c(s.as_ref());
    assert_eq!(cs.lines(), &["dec a", "nop", "jnz a 2", "hlt"]);
    assert_eq!(cs.annotation(2), Some("a=1"));
    assert_eq!(cs.annotation(3), Some("end"));
    assert_eq!(cs.annotation(1), None);
    assert_eq!(cs.highlight_of(3), Some("bad"));
    assert_eq!(cs.pc(), Some(1), "pc not shifted");

    patch(&mut s, json!([{"op":"delete_line","line":2}])).unwrap();
    let cs = c(s.as_ref());
    assert_eq!(cs.lines(), &["dec a", "nop", "hlt"]);
    assert_eq!(cs.annotations().collect::<Vec<_>>(), vec![(2, "end")]);
    assert_eq!(cs.highlight_of(2), Some("bad"));

    patch(&mut s, json!([{"op":"annotate","line":2,"text":""},{"op":"pc","line":null},{"op":"clear_highlight"}]))
        .unwrap();
    let cs = c(s.as_ref());
    assert_eq!(cs.annotation(2), None);
    assert_eq!(cs.pc(), None);
    assert_eq!(cs.highlight_of(2), None);

    assert!(is_bad(patch(&mut s, json!([{"op":"edit_line","line":3,"text":"x"}]))));
    assert!(is_bad(patch(&mut s, json!([{"op":"delete_line","line":3}]))));
    assert!(is_bad(patch(&mut s, json!([{"op":"insert_line","line":4,"text":"x"}]))));
    assert!(is_bad(patch(&mut s, json!([{"op":"annotate","line":9,"text":"x"}]))));
    patch(&mut s, json!([{"op":"insert_line","line":3,"text":"tail"}])).unwrap();
    assert_eq!(c(s.as_ref()).len(), 4);
    assert!(is_bad(s.apply_snapshot(&json!({"lines": "x"}))));
}

// ------------------------------------------------------------------ memory

fn mem(s: &dyn ViewState) -> &MemoryState {
    as_::<MemoryState>(s)
}

#[test]
fn memory_ops() {
    let mut s = init("memory", json!({"radix": 16, "width": 8}));
    s.apply_snapshot(&json!({"cells": [1, 2, 3], "base": 100})).unwrap();
    let ms = mem(s.as_ref());
    assert_eq!((ms.base(), ms.end(), ms.len()), (100, 103, 3));
    assert_eq!(ms.get(101), Some(2));
    assert_eq!(ms.get(99), None);
    assert_eq!(ms.radix(), 16);
    assert_eq!(ms.row_width(), 8);
    assert_eq!(ms.format_value(255), "ff");
    assert_eq!(ms.format_value(-16), "-10");
    assert_eq!(ms.format_value(0), "0");

    patch(
        &mut s,
        json!([
            {"op":"set","addr":100,"v":-5},
            {"op":"set","addr":105,"v":7},
            {"op":"pointer","name":"ip","addr":101},
            {"op":"pointer","name":"sp","addr":101},
            {"op":"highlight","addrs":[105],"style":"current"},
        ]),
    )
    .unwrap();
    let ms = mem(s.as_ref());
    assert_eq!(ms.cells(), &[-5, 2, 3, 0, 0, 7]);
    assert_eq!(ms.pointers_at(101), vec!["ip", "sp"]);
    assert_eq!(ms.pointer("ip"), Some(101));
    assert_eq!(ms.highlight_of(105), Some("current"));
    patch(&mut s, json!([{"op":"pointer","name":"ip","addr":null},{"op":"clear_highlight","style":"current"}]))
        .unwrap();
    assert_eq!(mem(s.as_ref()).pointer("ip"), None);
    assert_eq!(mem(s.as_ref()).highlight_of(105), None);

    assert!(is_bad(patch(&mut s, json!([{"op":"set","addr":99,"v":1}]))));
    assert!(is_bad(patch(&mut s, json!([{"op":"set","addr":100 + (1i64 << 30),"v":1}]))));
    assert!(is_bad(patch(&mut s, json!([{"op":"set","addr":i64::MIN,"v":1}]))));
    assert_eq!(mem(s.as_ref()).len(), 6);
    assert!(is_bad(s.apply_snapshot(&json!({"cells": ["x"]}))));

    let r = KindRegistry::builtin();
    assert!(r.get("memory").unwrap().init(&json!({"radix": 7})).is_err());
    assert!(r.get("memory").unwrap().init(&json!({"width": 0})).is_err());
    let d = init("memory", Value::Null);
    assert_eq!((mem(d.as_ref()).radix(), mem(d.as_ref()).row_width()), (10, 16));
}

// ------------------------------------------------------------------ series

fn se(s: &dyn ViewState) -> &SeriesState {
    as_::<SeriesState>(s)
}

#[test]
fn series_ops() {
    let mut s = init("series", Value::Null);
    s.apply_snapshot(&json!({"series": {"b": [1.0], "a": [2.0, 3.0]}})).unwrap();
    patch(&mut s, json!([{"op":"push","name":"b","v":-1.5},{"op":"push","name":"c","v":10}])).unwrap();
    let ss = se(s.as_ref());
    assert_eq!(ss.names().collect::<Vec<_>>(), vec!["a", "b", "c"]);
    assert_eq!(ss.get("b"), Some(&[1.0, -1.5][..]));
    assert_eq!(ss.max_len(), 2);
    assert_eq!(ss.y_range(), Some((-1.5, 10.0)));
    patch(&mut s, json!([{"op":"clear","name":"a"},{"op":"clear","name":"missing"}])).unwrap();
    assert_eq!(se(s.as_ref()).len(), 2);
    patch(&mut s, json!([{"op":"clear"}])).unwrap();
    assert!(se(s.as_ref()).is_empty());
    assert_eq!(se(s.as_ref()).y_range(), None);
    assert!(is_bad(patch(&mut s, json!([{"op":"push","name":"a","v":"x"}]))));
    assert!(is_bad(s.apply_snapshot(&json!({"series": [1]}))));
}

// ------------------------------------------------------------------ highlights

#[test]
fn highlights_api() {
    let mut h: Highlights<u32> = Highlights::new();
    h.add("a", [1, 2]);
    h.add("b", [2, 3]);
    assert_eq!(h.style_of(&2), Some("b"));
    assert_eq!(h.style_of(&1), Some("a"));
    assert!(h.contains("a", &2));
    assert_eq!(h.len(), 4);
    assert_eq!(h.styles().collect::<Vec<_>>(), vec!["a", "b"]);
    let mut k: Vec<_> = h.keys("b").copied().collect();
    k.sort();
    assert_eq!(k, vec![2, 3]);
    assert_eq!(h.iter().count(), 4);
    assert_eq!(h.to_json(), json!({"a": [1, 2], "b": [2, 3]}));
    h.clear(Some("b"));
    assert_eq!(h.style_of(&2), Some("a"));
    h.clear(None);
    assert!(h.is_empty());
}

#[test]
fn custom_kind_via_fn_kind() {
    #[derive(Debug, Clone)]
    struct Counter(i64);
    impl ViewState for Counter {
        fn kind(&self) -> &str {
            "counter"
        }
        fn apply_snapshot(&mut self, data: &Value) -> Result<(), VizError> {
            self.0 = data.as_i64().ok_or(VizError::BadData { kind: "counter".into(), message: "int".into() })?;
            Ok(())
        }
        fn apply_patch(&mut self, ops: &[Value]) -> Result<(), VizError> {
            self.0 += ops.len() as i64;
            Ok(())
        }
        fn as_any(&self) -> &dyn std::any::Any {
            self
        }
        fn approx_bytes(&self) -> usize {
            8
        }
    }
    let mut r = KindRegistry::builtin();
    r.register(std::sync::Arc::new(FnKind::new("counter", |_| Ok(Box::new(Counter(0))))));
    let mut s = r.get("counter").unwrap().init(&Value::Null).unwrap();
    s.apply_snapshot(&json!(5)).unwrap();
    s.apply_patch(&[json!({}), json!({})]).unwrap();
    assert_eq!(s.as_any().downcast_ref::<Counter>().unwrap().0, 7);
    assert!(state_to_json(s.as_ref()).is_none());
}
