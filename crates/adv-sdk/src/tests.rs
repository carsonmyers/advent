//! Protocol-layer tests: gating, frame snapshots, patch coalescing, instrumentation, run_with.

use crate::kit::*;
use crate::{Ctx, Input, run_with};
use adv_protocol::{Format, Invocation, Line, Message, parse_line};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::io::Write;
use std::rc::Rc;

#[derive(Clone, Default)]
struct Buf(Rc<RefCell<Vec<u8>>>);
impl Write for Buf {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        self.0.borrow_mut().extend_from_slice(b);
        Ok(b.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}
impl Buf {
    fn text(&self) -> String {
        String::from_utf8(self.0.borrow().clone()).unwrap()
    }
    /// Every line must be a valid protocol message.
    fn msgs(&self) -> Vec<Message> {
        self.text()
            .lines()
            .map(|l| match parse_line(l) {
                Line::Message(m) => m,
                other => panic!("not a message: {other:?}"),
            })
            .collect()
    }
}

fn kinds(msgs: &[Message]) -> Vec<String> {
    msgs.iter().map(|m| serde_json::to_value(m).unwrap()["$adv"].as_str().unwrap().to_string()).collect()
}

fn ctx(v: u8) -> (Ctx, Buf) {
    let b = Buf::default();
    (Ctx::to_writer(v, b.clone()), b)
}

#[test]
fn gating_by_verbosity() {
    for v in 0..=3u8 {
        let (c, b) = ctx(v);
        c.log("hi");
        c.value("x", 1);
        let g = c.grid("g", ["ab"]);
        g.set((0, 0), '#');
        c.frame("f");
        c.emitter().flush();
        drop(c);
        let k = kinds(&b.msgs());
        let expect: &[&str] = match v {
            0 => &[],
            1 => &["log", "value"],
            2 => &["log", "value", "view", "snapshot", "snapshot", "frame"],
            _ => &["log", "value", "view", "snapshot", "patch", "frame"],
        };
        assert_eq!(k, expect, "verbosity {v}");
    }
}

#[test]
fn v2_snapshot_and_highlight_reapply() {
    let (c, b) = ctx(2);
    let g = c.grid("g", ["...", "..."]).title("Map");
    g.set((1, 1), '#');
    g.highlight([(0, 0)], "path");
    c.frame("1");
    g.highlight([(2, 0)], "frontier"); // decoration-only change
    c.frame("2");
    c.frame("3"); // nothing changed
    c.emitter().flush();
    let m = b.msgs();
    assert_eq!(kinds(&m), ["view", "snapshot", "snapshot", "patch", "frame", "patch", "frame", "frame"]);
    assert_eq!(
        m[0],
        Message::View { id: "g".into(), kind: "grid".into(), title: Some("Map".into()), props: Value::Null }
    );
    assert_eq!(m[2], Message::Snapshot { id: "g".into(), data: json!({"rows": ["...", ".#."]}) });
    assert_eq!(
        m[3],
        Message::Patch { id: "g".into(), ops: vec![json!({"op":"highlight","cells":[[0,0]],"style":"path"})] }
    );
    let Message::Patch { ops, .. } = &m[5] else { panic!() };
    assert_eq!(ops[0], json!({"op":"clear_highlight","style":null}));
    assert_eq!(ops.len(), 4); // clear, clear_markers, frontier, path
}

#[test]
fn v3_coalesces_patches_in_order() {
    let (c, b) = ctx(3);
    let a = c.array("a", [1, 2]);
    let m = c.map("m").sorted(true);
    a.push(3);
    a.swap(0, 1);
    m.set("k", "v");
    a.pointer("lo", Some(0));
    c.emitter().flush();
    let msgs = b.msgs();
    assert_eq!(kinds(&msgs), ["view", "snapshot", "view", "snapshot", "patch", "patch", "patch"]);
    assert_eq!(msgs[3], Message::Snapshot { id: "m".into(), data: json!({"entries": []}) });
    assert_eq!(
        msgs[4],
        Message::Patch { id: "a".into(), ops: vec![json!({"op":"push","v":3}), json!({"op":"swap","i":0,"j":1})] }
    );
    assert_eq!(
        msgs[2],
        Message::View { id: "m".into(), kind: "map".into(), title: None, props: json!({"sorted": true}) }
    );
}

#[test]
fn grid_show_auto_patches() {
    let (c, b) = ctx(3);
    let mut g = grid("ab\ncd\n");
    g.show(&c, "g");
    g.set((1, 0), 'X');
    let mut clone = g.clone();
    clone.set((0, 0), 'Y'); // clones are not linked
    c.emitter().flush();
    let m = b.msgs();
    assert_eq!(
        m.last().unwrap(),
        &Message::Patch { id: "g".into(), ops: vec![json!({"op":"set","x":1,"y":0,"v":"X"})] }
    );
    // below 2, show does nothing
    let (c, b) = ctx(1);
    let mut g = grid("ab\n");
    assert!(!g.show(&c, "g").enabled());
    g.set((0, 0), 'z');
    c.emitter().flush();
    assert!(b.text().is_empty());
}

#[test]
fn bfs_viz_frames() {
    let (c, b) = ctx(2);
    let mut g = grid("S..\n.#.\n..E\n");
    g.show(&c, "map");
    let goal = g.find(&'E').unwrap();
    let r = bfs_viz(g.find(&'S').unwrap(), |&p| g.neighbors4(p).filter(|&q| g[q] != '#'), |&p| p == goal, (&c, "map"));
    assert_eq!(r.goal_dist(), Some(4));
    c.emitter().flush();
    let m = b.msgs();
    let labels: Vec<_> =
        m.iter().filter_map(|m| if let Message::Frame { label } = m { label.clone() } else { None }).collect();
    assert_eq!(labels, ["bfs depth 0", "bfs depth 1", "bfs depth 2", "bfs depth 3", "bfs depth 4", "path"]);
    // the last decoration patch has the path
    let last_patch =
        m.iter().rev().find_map(|m| if let Message::Patch { ops, .. } = m { Some(ops.clone()) } else { None }).unwrap();
    assert!(last_patch.iter().any(|o| o["style"] == "path" && o["cells"].as_array().unwrap().len() == 5));
}

#[test]
fn custom_view_v2_queues_ops() {
    let (c, b) = ctx(2);
    let v = c.custom("asm", "vm", json!({"regs": 4}));
    v.snapshot(json!({"pc": 0}));
    c.frame("");
    v.op(json!({"op": "step"}));
    c.frame("");
    c.emitter().flush();
    let m = b.msgs();
    assert_eq!(kinds(&m), ["view", "snapshot", "frame", "patch", "frame"]);
    assert_eq!(m[0], Message::View { id: "vm".into(), kind: "asm".into(), title: None, props: json!({"regs": 4}) });
}

fn inv(part: u8, verbosity: u8, format: Format) -> Invocation {
    let mut i = Invocation::new("aoc", 2025, 1, part);
    i.verbosity = verbosity;
    i.format = format;
    i
}

fn part1(inp: &Input, ctx: &mut Ctx) -> i64 {
    ctx.log("summing");
    inp.ints().iter().sum()
}
fn part2(_: &Input, _: &mut Ctx) -> i64 {
    todo!()
}

#[test]
fn run_with_modes() {
    // plain: only the answer on stdout, logs on stderr at v1
    let (out, err) = (Buf::default(), Buf::default());
    let code = run_with(
        inv(1, 1, Format::Plain),
        "1 2 -3 10".into(),
        Box::new(out.clone()),
        Box::new(err.clone()),
        part1,
        part2,
    );
    assert_eq!((code, out.text().as_str(), err.text().as_str()), (0, "10\n", "summing\n"));

    // ndjson
    let out = Buf::default();
    let code = run_with(
        inv(1, 0, Format::Ndjson),
        "4 5".into(),
        Box::new(out.clone()),
        Box::new(std::io::sink()),
        part1,
        part2,
    );
    assert_eq!(code, 0);
    let m = out.msgs();
    assert!(matches!(&m[0], Message::Hello { protocol: 1, .. }));
    assert_eq!(m[1], Message::answer(9));

    // todo!() part
    let out = Buf::default();
    let code =
        run_with(inv(2, 0, Format::Ndjson), "".into(), Box::new(out.clone()), Box::new(std::io::sink()), part1, part2);
    assert_eq!(code, crate::exit::NOT_IMPLEMENTED);
    let Message::Error { msg } = out.msgs().pop().unwrap() else { panic!() };
    assert!(msg.starts_with("part 2 is not implemented yet"), "{msg}");

    // panic
    let out = Buf::default();
    let code = run_with(
        inv(1, 0, Format::Ndjson),
        "".into(),
        Box::new(out.clone()),
        Box::new(std::io::sink()),
        |_, _| -> i64 { panic!("boom {}", 7) },
        part2,
    );
    assert_eq!(code, crate::exit::PANIC);
    let Message::Error { msg } = out.msgs().pop().unwrap() else { panic!() };
    assert!(msg.contains("boom 7") && msg.contains("tests.rs"), "{msg}");

    // unknown part
    let code = run_with(
        inv(3, 0, Format::Ndjson),
        "".into(),
        Box::new(std::io::sink()),
        Box::new(std::io::sink()),
        part1,
        part2,
    );
    assert_eq!(code, crate::exit::USAGE);
}

#[test]
fn million_patches_is_fast() {
    let out = Buf::default();
    let c = Ctx::to_writer(3, out.clone());
    let mut g = Grid::new(100, 100, 0u8);
    g.show(&c, "g");
    let t = std::time::Instant::now();
    for i in 0..1_000_000usize {
        g.set(((i % 100) as i64, ((i / 100) % 100) as i64), (i % 10) as u8);
    }
    c.emitter().flush();
    let el = t.elapsed();
    let lines = out.text().lines().count();
    // 1M ops coalesced 1024 per line
    assert!(lines < 1100, "{lines} lines");
    // generous bound for debug builds; release is ~10x faster
    assert!(el.as_secs() < 20, "took {el:?}");
    eprintln!("1M grid patches: {el:?}, {} bytes", out.text().len());
}
