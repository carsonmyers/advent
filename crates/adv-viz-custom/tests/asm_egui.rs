#![cfg(feature = "egui")]
//! Headless egui rendering of `asm`: no panics, the expected text, jump curves and a tooltip.

use adv_viz::ViewState;
use adv_viz_custom::asm::AsmState;
use adv_viz_custom::asm::egui::{AsmEgui, heat_color, tooltip_text};
use adv_viz_egui::{EguiCtx, EguiRegistry, EguiRenderer};
use egui::epaint::{ClippedShape, Shape};
use egui::{Color32, Context, Event, FullOutput, Pos2, RawInput, Rect, vec2};
use serde_json::{Value, json};

fn sample() -> AsmState {
    let mut s = AsmState::new(&json!({"registers": ["a", "b"]})).unwrap();
    s.apply_snapshot(
        &json!({"program": ["cpy 2 a", "dec a", "jnz a -1", "out a", "jnz 1 9"], "registers": {"a": 0, "b": 7}}),
    )
    .unwrap();
    s.apply_patch(&[
        json!({"op": "step", "pc": 1, "regs": {"a": 2}}),
        json!({"op": "step", "pc": 2, "regs": {"a": 1}}),
        json!({"op": "edit", "line": 1, "opcode": "inc"}),
        json!({"op": "out", "value": 42}),
        json!({"op": "mark", "line": 3, "style": "good"}),
    ])
    .unwrap();
    s
}

fn input(events: Vec<Event>) -> RawInput {
    RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(900.0, 500.0))),
        max_texture_side: Some(4096),
        events,
        ..Default::default()
    }
}

fn frame(ctx: &Context, events: Vec<Event>, f: &mut dyn FnMut(&mut egui::Ui)) -> Vec<ClippedShape> {
    let mut out: FullOutput = ctx.run_ui(input(events), |ui| {
        egui::CentralPanel::default().show(ui, |ui| f(ui));
    });
    out.textures_delta.clear();
    std::mem::take(&mut out.shapes)
}

fn walk<'a>(s: &'a Shape, out: &mut Vec<&'a Shape>) {
    match s {
        Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
        s => out.push(s),
    }
}

fn flat(shapes: &[ClippedShape]) -> Vec<&Shape> {
    let mut v = vec![];
    for c in shapes {
        walk(&c.shape, &mut v);
    }
    v
}

fn texts(shapes: &[ClippedShape]) -> Vec<(String, Pos2)> {
    flat(shapes)
        .into_iter()
        .filter_map(|s| match s {
            Shape::Text(t) => Some((t.galley.text().to_string(), t.pos)),
            _ => None,
        })
        .collect()
}

#[test]
fn renders_listing_registers_status_and_curves() {
    let s = sample();
    let ctx = Context::default();
    let mut ectx = EguiCtx { id_salt: "t/vm".into(), ..Default::default() };
    let shapes = frame(&ctx, vec![], &mut |ui| AsmEgui.ui(&s, ui, &mut ectx));
    let t: Vec<String> = texts(&shapes).into_iter().map(|(s, _)| s).collect();
    for want in ["cpy 2 a", "inc a", "(was: dec a)", "~", "registers", "running", "42"] {
        assert!(t.iter().any(|x| x.contains(want)), "missing {want:?} in {t:?}");
    }
    assert!(t.iter().any(|x| x.starts_with('▶') && x.contains('2')), "pc marker: {t:?}");
    assert!(!t.iter().any(|x| x == "↯"), "`↯` is only drawn for the pc line's out-of-program target");
    let curves = flat(&shapes).into_iter().filter(|s| matches!(s, Shape::CubicBezier(_))).count();
    assert!(curves >= 1, "jump curves drawn");
}

/// Regression: listing rows inherited a left-to-right layout, so every row after the first was
/// placed off to the right (only line 0 was visible in the real app).
#[test]
fn listing_rows_stack_vertically() {
    let s = sample();
    let ctx = Context::default();
    let mut ectx = EguiCtx { id_salt: "t/stack".into(), ..Default::default() };
    let shapes = frame(&ctx, vec![], &mut |ui| AsmEgui.ui(&s, ui, &mut ectx));
    let pos = |want: &str| texts(&shapes).into_iter().find(|(t, _)| t == want).map(|(_, p)| p).unwrap();
    let (first, third, last) = (pos("cpy 2 a"), pos("jnz a -1"), pos("jnz 1 9"));
    assert!((first.x - third.x).abs() < 0.5 && (first.x - last.x).abs() < 0.5, "{first:?} {third:?} {last:?}");
    assert!(first.y < third.y && third.y < last.y, "{first:?} {third:?} {last:?}");
}

#[test]
fn tooltip_text_and_hover() {
    let s = sample();
    let tip = tooltip_text(&s, 1);
    assert!(tip.starts_with("line 1: inc a"), "{tip}");
    assert!(tip.contains("executed 1 time\n"), "{tip}");
    assert!(tip.contains("original: dec a (edited 1×)"), "{tip}");
    let tip = tooltip_text(&s, 2);
    assert!(tip.contains("executed 0 times") && tip.contains("jump → 1"), "{tip}");
    assert!(tooltip_text(&s, 4).contains("jump → 13 (outside the program)"));
    assert!(tooltip_text(&s, 3).contains("mark: good"));
    assert_eq!(tooltip_text(&s, 99), "");

    // Hover the `cpy 2 a` row and expect the tooltip to be painted.
    let ctx = Context::default();
    ctx.global_style_mut(|st| st.interaction.tooltip_delay = 0.0);
    let mut ectx = EguiCtx { id_salt: "t/vm".into(), ..Default::default() };
    let shapes = frame(&ctx, vec![], &mut |ui| AsmEgui.ui(&s, ui, &mut ectx));
    let (_, pos) = texts(&shapes).into_iter().find(|(t, _)| t == "cpy 2 a").unwrap();
    let at = pos + vec2(4.0, 4.0);
    let mut found = vec![];
    for _ in 0..4 {
        let shapes = frame(&ctx, vec![Event::PointerMoved(at)], &mut |ui| AsmEgui.ui(&s, ui, &mut ectx));
        found = texts(&shapes).into_iter().map(|(t, _)| t).collect();
    }
    assert!(found.iter().any(|t| t.contains("line 0: cpy 2 a") && t.contains("executed 1 time")), "{found:?}");
}

#[test]
fn degenerate_states_and_registry() {
    let mut reg = EguiRegistry::builtin();
    adv_viz_custom::register_egui(&mut reg);
    assert!(reg.get("asm").is_some());
    let ctx = Context::default();
    let empty = AsmState::new(&Value::Null).unwrap();
    let mut halted = sample();
    halted.apply_patch(&[json!({"op": "halt", "reason": "bye"}), json!({"op": "step", "pc": 77})]).unwrap();
    let big = {
        let mut b = AsmState::new(&Value::Null).unwrap();
        let prog: Vec<String> = (0..20_000).map(|i| format!("jnz a {}", (i % 7) as i64 - 3)).collect();
        b.apply_snapshot(&json!({"program": prog, "pc": 15_000})).unwrap();
        b
    };
    let text = adv_viz::KindRegistry::builtin().get("text").unwrap().init(&Value::Null).unwrap();
    for st in [&empty as &dyn ViewState, &halted, &big, text.as_ref()] {
        let mut ectx = EguiCtx { id_salt: "d".into(), ..Default::default() };
        for _ in 0..2 {
            let shapes = frame(&ctx, vec![], &mut |ui| reg.get("asm").unwrap().ui(st, ui, &mut ectx));
            assert!(!shapes.is_empty());
        }
    }
    let shapes = frame(&ctx, vec![], &mut |ui| AsmEgui.ui(&halted, ui, &mut EguiCtx::default()));
    assert!(texts(&shapes).iter().any(|(t, _)| t == "HALTED"));
    // pc 15000 of the big program is scrolled into view
    let mut ectx = EguiCtx { id_salt: "big".into(), ..Default::default() };
    let mut t = vec![];
    for _ in 0..3 {
        t = texts(&frame(&ctx, vec![], &mut |ui| AsmEgui.ui(&big, ui, &mut ectx)));
    }
    assert!(t.iter().any(|(s, _)| s.starts_with('▶') && s.contains("15000")), "pc row visible");
    assert_eq!(heat_color(Color32::BLACK, 0, 0.0), Color32::BLACK);
    assert_ne!(heat_color(Color32::BLACK, 3, 1.0), Color32::BLACK);
}
