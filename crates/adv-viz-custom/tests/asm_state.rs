//! `AsmState`: snapshot and every op (including errors), register order, heat, jump targets.

use adv_viz::{KindRegistry, ViewState, VizError};
use adv_viz_custom::asm::{AsmOp, AsmProps, AsmSnapshot, AsmState, KIND, ProgramLine};
use serde_json::{Value, json};

fn state(props: Value, data: Value) -> AsmState {
    let mut s = AsmState::new(&props).unwrap();
    s.apply_snapshot(&data).unwrap();
    s
}

fn basic() -> AsmState {
    state(
        json!({"registers": ["a", "b"]}),
        json!({"program": ["cpy 2 a", "dec a", "jnz a -1", "out a"], "registers": {"b": 5, "a": 0}}),
    )
}

fn err_msg(r: Result<(), VizError>) -> String {
    match r {
        Err(VizError::BadData { kind, message }) => {
            assert_eq!(kind, KIND);
            message
        }
        other => panic!("expected BadData, got {other:?}"),
    }
}

#[test]
fn registration_and_props() {
    let mut reg = KindRegistry::builtin();
    adv_viz_custom::register_kinds(&mut reg);
    let s = reg.get("asm").unwrap().init(&Value::Null).unwrap();
    assert_eq!(s.kind(), "asm");
    let a = s.as_any().downcast_ref::<AsmState>().unwrap();
    assert_eq!(a.props(), &AsmProps::default());
    assert!(a.props().arrows);
    assert_eq!(a.props().radix, 10);
    assert!(reg.get("asm").unwrap().init(&json!({"radix": 7})).is_err());
    assert!(reg.get("asm").unwrap().init(&json!({"arrows": "yes"})).is_err());
    // unknown props are ignored
    assert!(AsmState::new(&json!({"whatever": 1})).is_ok());
}

#[test]
fn snapshot_text_and_instr_lines() {
    let s = state(
        Value::Null,
        json!({"program": ["jio a, +22 ; comment", {"op": "jnz", "args": ["c", -2]}, {"op": "inc", "args": ["a"], "original": "dec a"}],
               "pc": 1, "output": [1], "step": 9, "halted": true, "counts": [4, 2]}),
    );
    assert_eq!(s.len(), 3);
    let l0 = s.line(0).unwrap();
    assert_eq!((l0.op(), l0.args()), ("jio", &["a".to_string(), "+22".to_string()][..]));
    assert_eq!(l0.text(), "jio a, +22 ; comment");
    assert!(!l0.is_modified());
    assert_eq!(s.line(1).unwrap().text(), "jnz c -2");
    assert!(s.line(2).unwrap().is_modified());
    assert_eq!(s.line(2).unwrap().original(), "dec a");
    assert_eq!((s.pc(), s.pc_line(), s.steps(), s.halted()), (1, Some(1), 9, true));
    assert_eq!(s.counts(), &[4, 2, 0]);
    assert_eq!(s.max_count(), 4);
    assert_eq!(s.output(), &[json!(1)]);
}

#[test]
fn bad_snapshot_changes_nothing() {
    let mut s = basic();
    let before = s.to_json();
    for bad in [json!({}), json!({"program": 3}), json!({"program": [], "registers": {"a": "x"}}), json!([1])] {
        assert!(err_msg(s.apply_snapshot(&bad)).starts_with("snapshot:"));
        assert_eq!(s.to_json(), before);
    }
}

#[test]
fn register_display_order() {
    let mut s = basic();
    // props order a, b; snapshot had b first.
    let names: Vec<_> = s.registers().iter().map(|r| r.name.as_str()).collect();
    assert_eq!(names, ["a", "b"]);
    s.apply_patch(&[
        json!({"op": "set_reg", "name": "z", "value": 1}),
        json!({"op": "set_reg", "name": "y", "value": 2}),
    ])
    .unwrap();
    let names: Vec<_> = s.registers().iter().map(|r| r.name.as_str()).collect();
    assert_eq!(names, ["a", "b", "z", "y"]);
    // a listed register arriving late is inserted at its place
    let mut t = state(json!({"registers": ["a", "b", "c"]}), json!({"program": [], "registers": {"c": 1}}));
    t.apply_patch(&[
        json!({"op": "set_reg", "name": "x", "value": 0}),
        json!({"op": "set_reg", "name": "b", "value": 0}),
    ])
    .unwrap();
    let names: Vec<_> = t.registers().iter().map(|r| r.name.as_str()).collect();
    assert_eq!(names, ["b", "c", "x"]);
}

#[test]
fn step_counts_and_change_flags() {
    let mut s = basic();
    s.apply_patch(&[json!({"op": "step", "pc": 1, "regs": {"a": 2}})]).unwrap();
    assert_eq!((s.pc(), s.steps(), s.exec_count(0)), (1, 1, 1));
    assert!(s.registers()[0].changed && !s.registers()[1].changed);
    assert_eq!(s.register("a"), Some(2));
    // next step clears the flags of the previous one
    s.apply_patch(&[json!({"op": "step", "pc": 2, "regs": {"b": 6}})]).unwrap();
    assert!(!s.registers()[0].changed && s.registers()[1].changed);
    // explicit `executed`
    s.apply_patch(&[json!({"op": "step", "pc": 1, "executed": 2}), json!({"op": "step", "pc": 2})]).unwrap();
    assert_eq!(s.counts(), &[1, 2, 1, 0]);
    assert!(!s.registers().iter().any(|r| r.changed));
    // a pc outside the program is fine and counts nothing when executed
    s.apply_patch(&[json!({"op": "step", "pc": 99}), json!({"op": "step", "pc": -1})]).unwrap();
    assert_eq!(s.pc_line(), None);
    assert_eq!(s.counts().iter().sum::<u64>(), 5);
    assert_eq!(s.max_count(), 2);
    assert_eq!(s.hotness(1), 1.0);
    assert!(s.hotness(0) > 0.0 && s.hotness(0) < 1.0);
    assert_eq!(s.hotness(3), 0.0);
    // set_reg adds to the change flags
    s.apply_patch(&[json!({"op": "set_reg", "name": "a", "value": -3})]).unwrap();
    assert!(s.registers()[0].changed);
    assert!(err_msg(s.apply_patch(&[json!({"op": "set_reg", "name": "", "value": 1})])).contains("empty register"));
}

#[test]
fn edit_variants_and_errors() {
    let mut s = basic();
    s.apply_patch(&[json!({"op": "edit", "line": 1, "opcode": "inc"})]).unwrap();
    let l = s.line(1).unwrap();
    assert_eq!((l.text(), l.original(), l.op(), l.edits()), ("inc a", "dec a", "inc", 1));
    assert!(l.is_modified());
    assert_eq!(s.last_edit(), Some(1));
    assert_eq!(s.modified_count(), 1);
    // editing back to the original text un-modifies the line
    s.apply_patch(&[json!({"op": "edit", "line": 1, "text": "dec a"})]).unwrap();
    assert!(!s.line(1).unwrap().is_modified());
    assert_eq!(s.line(1).unwrap().edits(), 2);
    // args (and opcode + args)
    s.apply_patch(&[json!({"op": "edit", "line": 2, "args": ["b", 3]})]).unwrap();
    assert_eq!(s.line(2).unwrap().text(), "jnz b 3");
    s.apply_patch(&[json!({"op": "edit", "line": 2, "opcode": "cpy", "args": [1, "c"]})]).unwrap();
    assert_eq!(s.line(2).unwrap().text(), "cpy 1 c");
    assert_eq!(s.line(2).unwrap().original(), "jnz a -1");
    // a step clears the "just edited" line
    s.apply_patch(&[json!({"op": "step", "pc": 0})]).unwrap();
    assert_eq!(s.last_edit(), None);

    let before = s.to_json();
    assert!(err_msg(s.apply_patch(&[json!({"op": "edit", "line": 9, "text": "x"})])).contains("out of range"));
    assert!(err_msg(s.apply_patch(&[json!({"op": "edit", "line": 0})])).contains("needs"));
    assert!(
        err_msg(s.apply_patch(&[json!({"op": "edit", "line": 0, "text": "a", "opcode": "b"})])).contains("not both")
    );
    assert!(err_msg(s.apply_patch(&[json!({"op": "edit", "line": 0, "opcode": " "})])).contains("empty"));
    assert_eq!(s.to_json(), before);
}

#[test]
fn out_halt_mark() {
    let mut s = state(json!({"radix": 16}), json!({"program": ["out a", "nop"]}));
    s.apply_patch(&[
        json!({"op": "out", "value": 255}),
        json!({"op": "out", "value": "x"}),
        json!({"op": "out", "value": -16}),
    ])
    .unwrap();
    assert_eq!(s.output_text(), "ff,x,-10");
    assert!(!s.halted());
    s.apply_patch(&[json!({"op": "halt"})]).unwrap();
    assert!(s.halted() && s.halt_reason().is_none());
    s.apply_patch(&[json!({"op": "halt", "reason": "done"})]).unwrap();
    assert_eq!(s.halt_reason(), Some("done"));
    s.apply_patch(&[json!({"op": "mark", "line": 1, "style": "bad"})]).unwrap();
    assert_eq!(s.line(1).unwrap().mark(), Some("bad"));
    s.apply_patch(&[json!({"op": "mark", "line": 1, "style": null})]).unwrap();
    assert_eq!(s.line(1).unwrap().mark(), None);
    assert!(err_msg(s.apply_patch(&[json!({"op": "mark", "line": 2, "style": "bad"})])).contains("out of range"));
    // a new snapshot resets marks, output, halted, heat
    s.apply_patch(&[json!({"op": "mark", "line": 0, "style": "good"}), json!({"op": "step", "pc": 1})]).unwrap();
    s.apply_snapshot(&json!({"program": ["out a", "nop"]})).unwrap();
    assert!(s.line(0).unwrap().mark().is_none() && s.output().is_empty() && !s.halted() && s.max_count() == 0);
    assert_eq!(s.format_value(10), "a");
}

#[test]
fn patch_errors_are_per_op() {
    let mut s = basic();
    let r = s.apply_patch(&[
        json!({"op": "nope"}),
        json!({"op": "step", "pc": 1}),
        json!({"op": "step"}),
        json!({"op": "out", "value": 1}),
    ]);
    let m = err_msg(r);
    assert!(m.starts_with("op #0:"), "{m}");
    assert_eq!((s.pc(), s.steps(), s.output().len()), (1, 1, 1));
    assert!(err_msg(s.apply_patch(&[json!({"op": "out", "value": 1}), json!(5)])).starts_with("op #1:"));
}

#[test]
fn jump_targets() {
    let s = state(
        Value::Null,
        json!({"program": ["jnz a -2", "jmp +3", "jio a, +1", "JNZ 1 c", "cpy 1 -1", "inc a", "jz 0", "jgz a 2", "tgl 2", "jnz"]}),
    );
    assert_eq!(s.jump_target(0), Some(-2));
    assert_eq!(s.jump_target(1), Some(4));
    assert_eq!(s.jump_target(2), Some(3));
    assert_eq!(s.jump_target(3), None, "register operand");
    assert_eq!(s.jump_target(4), Some(3), "cpy with a numeric last arg (a toggled jnz)");
    assert_eq!(s.jump_target(5), None, "not a jump op");
    assert_eq!(s.jump_target(6), Some(6), "self jump");
    assert_eq!(s.jump_target(7), Some(9));
    assert_eq!(s.jump_target(8), None);
    assert_eq!(s.jump_target(9), None, "no args");
    assert_eq!(s.jump_target(99), None);
    assert_eq!(s.jump_targets().len(), 6);
    assert!(s.is_jump_op("JMP"));

    // absolute mode: unsigned operands are line numbers; signed stay relative
    let a = state(
        json!({"absolute_jumps": true, "jump_ops": ["goto", "Bra"]}),
        json!({"program": ["goto 3", "bra -1", "jnz a 2", "goto +1"]}),
    );
    assert_eq!(a.jump_target(0), Some(3));
    assert_eq!(a.jump_target(1), Some(0));
    assert_eq!(a.jump_target(2), None, "jnz isn't in the custom list");
    assert_eq!(a.jump_target(3), Some(4));
    // edits update the targets
    let mut e = a.clone();
    e.apply_patch(&[json!({"op": "edit", "line": 2, "opcode": "goto"})]).unwrap();
    assert_eq!(e.jump_target(2), Some(2));
}

#[test]
fn typed_protocol_round_trips() {
    let op = AsmOp::Edit { line: 3, op: Some("cpy".into()), args: None, text: None };
    let v = serde_json::to_value(&op).unwrap();
    assert_eq!(v, json!({"op": "edit", "line": 3, "opcode": "cpy"}));
    assert_eq!(serde_json::from_value::<AsmOp>(v).unwrap(), op);
    let snap = AsmSnapshot {
        program: vec![ProgramLine::Text("inc a".into())],
        pc: 0,
        registers: [("a".to_string(), 1)].into_iter().collect(),
        output: vec![],
        step: None,
        halted: false,
        counts: None,
    };
    let v = serde_json::to_value(&snap).unwrap();
    assert_eq!(v, json!({"program": ["inc a"], "pc": 0, "registers": {"a": 1}}));
    let mut s = AsmState::new(&Value::Null).unwrap();
    s.apply_snapshot(&v).unwrap();
    s.apply_patch(&[serde_json::to_value(AsmOp::Step { pc: 1, regs: Default::default(), executed: None }).unwrap()])
        .unwrap();
    assert_eq!(s.exec_count(0), 1);
    assert!(s.approx_bytes() > 0);
}
