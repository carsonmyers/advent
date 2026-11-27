#![cfg(feature = "tui")]
//! The `asm` TUI renderer, rendered into a `Buffer`.

use adv_viz::ViewState;
use adv_viz_custom::asm::tui::{AsmTui, HEAT_CHARS, heat_level};
use adv_viz_custom::asm::{AsmState, MODIFIED_STYLE};
use adv_viz_tui::{TuiCtx, TuiRegistry, TuiRenderer, style_color};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Modifier;
use serde_json::{Value, json};

fn state(props: Value, data: Value, ops: Value) -> AsmState {
    let mut s = AsmState::new(&props).unwrap();
    s.apply_snapshot(&data).unwrap();
    if let Value::Array(ops) = ops {
        s.apply_patch(&ops).unwrap();
    }
    s
}

fn render(s: &AsmState, w: u16, h: u16, ctx: &mut TuiCtx) -> Buffer {
    let area = Rect::new(0, 0, w, h);
    let mut buf = Buffer::empty(area);
    AsmTui.render(s, area, &mut buf, ctx);
    buf
}

fn row(buf: &Buffer, y: u16) -> String {
    (buf.area.x..buf.area.right()).map(|x| buf[(x, y)].symbol()).collect()
}

fn find(buf: &Buffer, y: u16, needle: &str) -> Option<u16> {
    let r = row(buf, y);
    r.find(needle).map(|b| r[..b].chars().count() as u16)
}

/// `cpy 2 a / dec a / jnz a -1 / out a` after two steps; line 1 toggled to `inc a`.
fn sample() -> AsmState {
    state(
        json!({"registers": ["a", "b"]}),
        json!({"program": ["cpy 2 a", "dec a", "jnz a -1", "out a"], "registers": {"a": 0, "b": 7}}),
        json!([
            {"op": "step", "pc": 1, "regs": {"a": 2}},
            {"op": "step", "pc": 2, "regs": {"a": 1}},
            {"op": "edit", "line": 1, "opcode": "inc"},
            {"op": "out", "value": 42},
            {"op": "mark", "line": 3, "style": "good"},
        ]),
    )
}

#[test]
fn pc_marker_modified_line_and_registers() {
    let s = sample();
    let buf = render(&s, 80, 8, &mut TuiCtx::default());
    let cur = style_color("current");
    // pc marker on line 2, column 1, in the `current` color
    assert_eq!(buf[(1, 2)].symbol(), "▶");
    assert_eq!(buf[(1, 2)].fg, cur);
    assert_eq!(buf[(1, 0)].symbol(), " ");
    // the pc line's text is bold
    let tx = find(&buf, 2, "jnz").unwrap();
    assert!(buf[(tx, 2)].modifier.contains(Modifier::BOLD));
    // modified line: `~ inc a  (was: dec a)` in the modified style, italic
    let r1 = row(&buf, 1);
    assert!(r1.contains("~ inc a  (was: dec a)"), "{r1:?}");
    let x = find(&buf, 1, "inc a").unwrap();
    assert_eq!(buf[(x, 1)].fg, style_color(MODIFIED_STYLE));
    assert!(buf[(x, 1)].modifier.contains(Modifier::ITALIC));
    assert!(buf[(x, 1)].modifier.contains(Modifier::UNDERLINED), "just edited");
    let was = find(&buf, 1, "(was").unwrap();
    assert_ne!(buf[(was, 1)].fg, style_color(MODIFIED_STYLE));
    // unmodified line has no `~`
    assert!(!row(&buf, 0).contains('~'));
    // marked line: background across the listing
    assert_eq!(buf[(10, 3)].bg, style_color("good"));
    // registers: `a` changed (highlighted background), `b` not
    let (ra, rb) = (1u16, 2u16);
    assert!(row(&buf, 0).contains("registers"));
    assert!(row(&buf, ra).contains('a') && row(&buf, rb).contains('7'));
    let ax = find(&buf, ra, "│a").unwrap() + 1;
    let vx = (ax..80).find(|&x| buf[(x, ra)].symbol() == "1").unwrap();
    assert_eq!(buf[(vx, ra)].bg, cur);
    assert!(buf[(vx, ra)].modifier.contains(Modifier::BOLD));
    let bx = (ax..80).find(|&x| buf[(x, rb)].symbol() == "7").unwrap();
    assert_ne!(buf[(bx, rb)].bg, cur);
    // status column
    let all: String = (0..8).map(|y| row(&buf, y)).collect::<Vec<_>>().join("\n");
    assert!(all.contains("step 2") && all.contains("pc 2") && all.contains("running"), "{all}");
    assert!(all.contains("edits 1") && all.contains("out (1)") && all.contains("42"), "{all}");
}

#[test]
fn hotness_gutter_and_arrow() {
    let s = sample();
    let buf = render(&s, 80, 8, &mut TuiCtx::default());
    // lines 0 and 1 ran once each (max 1): hottest shade; lines 2, 3 never ran
    assert_eq!(buf[(0, 0)].symbol(), "█");
    assert_eq!(buf[(0, 2)].symbol(), " ");
    assert_eq!(heat_level(0, 0.0), 0);
    assert_eq!(heat_level(1, 0.01), 1);
    assert_eq!(HEAT_CHARS[heat_level(5, 1.0)], '█');
    // jnz a -1 at pc 2 → target 1: arrow goes up from row 2 to row 1
    assert_eq!(buf[(2, 2)].symbol(), "└");
    assert_eq!(buf[(3, 2)].symbol(), "─");
    assert_eq!(buf[(2, 1)].symbol(), "┌");
    assert_eq!(buf[(3, 1)].symbol(), "►");
    assert_eq!(buf[(2, 0)].symbol(), " ");

    // a jump downwards with an intermediate line, and arrows off
    let d = state(Value::Null, json!({"program": ["jnz 1 3", "a", "b", "c"]}), Value::Null);
    let buf = render(&d, 80, 6, &mut TuiCtx::default());
    let col: Vec<&str> = (0..4).map(|y| buf[(2, y)].symbol()).collect();
    assert_eq!(col, ["┌", "│", "│", "└"]);
    let off = state(json!({"arrows": false}), json!({"program": ["jnz 1 3", "a", "b", "c"]}), Value::Null);
    let buf = render(&off, 80, 6, &mut TuiCtx::default());
    assert!(!row(&buf, 0).contains('┌'));
    // out-of-program target and self jump
    let x = state(Value::Null, json!({"program": ["jnz 1 9"]}), Value::Null);
    assert_eq!(render(&x, 80, 3, &mut TuiCtx::default())[(2, 0)].symbol(), "↯");
    let x = state(Value::Null, json!({"program": ["jmp 0"]}), Value::Null);
    assert_eq!(render(&x, 80, 3, &mut TuiCtx::default())[(2, 0)].symbol(), "↻");
}

#[test]
fn auto_scroll_follows_pc() {
    let prog: Vec<String> = (0..100).map(|i| format!("inc a ; {i}")).collect();
    let mut s = state(Value::Null, json!({"program": prog, "pc": 60}), Value::Null);
    let mut ctx = TuiCtx::default();
    let buf = render(&s, 80, 10, &mut ctx);
    let pc_row = (0..10).find(|&y| buf[(1, y)].symbol() == "▶").expect("pc visible");
    assert!(row(&buf, pc_row).contains("60 "));
    // user scroll stops following
    ctx.scroll.1 = 0;
    s.apply_patch(&[json!({"op": "step", "pc": 90})]).unwrap();
    let buf = render(&s, 80, 10, &mut ctx);
    assert!(row(&buf, 0).contains(" 0 "));
    ctx.auto_scroll = None;
    let buf = render(&s, 80, 10, &mut ctx);
    assert!((0..10).any(|y| buf[(1, y)].symbol() == "▶"));
}

#[test]
fn narrow_layout_halted_and_tiny_areas() {
    let mut s = sample();
    s.apply_patch(&[json!({"op": "halt"})]).unwrap();
    let buf = render(&s, 40, 6, &mut TuiCtx::default());
    assert!(row(&buf, 4).starts_with("a=1 b=7"), "{:?}", row(&buf, 4));
    let st = row(&buf, 5);
    assert!(st.contains("step 2 pc 2 out 42") && st.contains("HALTED"), "{st:?}");
    let wide = render(&s, 80, 8, &mut TuiCtx::default());
    let hx = find(&wide, 2, "HALTED").unwrap();
    assert_eq!(wide[(hx, 2)].fg, style_color("bad"));
    for (w, h) in [(0, 0), (1, 1), (3, 2), (48, 1), (47, 3)] {
        render(&s, w, h, &mut TuiCtx::default());
    }
    let empty = AsmState::new(&Value::Null).unwrap();
    assert!(row(&render(&empty, 60, 3, &mut TuiCtx::default()), 0).contains("(no program)"));
}

#[test]
fn registered_renderer_in_view_frame() {
    let mut reg = TuiRegistry::builtin();
    adv_viz_custom::register_tui(&mut reg);
    let r = reg.get("asm").unwrap();
    assert_eq!(r.kind(), "asm");
    // a non-asm state shows a notice instead of panicking
    let other = adv_viz::KindRegistry::builtin().get("text").unwrap().init(&Value::Null).unwrap();
    let area = Rect::new(0, 0, 30, 2);
    let mut buf = Buffer::empty(area);
    r.render(other.as_ref() as &dyn ViewState, area, &mut buf, &mut TuiCtx::default());
    assert!(row(&buf, 0).contains("not an asm state"));
}
