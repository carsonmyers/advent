//! The example solution's recorded output (`solutions/examples/vm-toggle`, sample.txt, part 1)
//! through `adv_viz::Timeline` with the custom kinds registered, then rendered in the TUI.
//!
//! Regenerate the fixtures (from `solutions/examples/vm-toggle`):
//! `cargo run --release --quiet -- --year 2015 --day 25 --part 1 --format ndjson --verbosity 3 < sample.txt > ../../../crates/adv-viz-custom/tests/fixtures/vm-toggle.v3.ndjson`
//! (and `--verbosity 2` for `vm-toggle.v2.ndjson`).

use adv_protocol::{Line, Message, parse_line};
use adv_viz::{KindRegistry, Timeline, TimelineConfig};
use adv_viz_custom::asm::AsmState;

const V3: &str = include_str!("fixtures/vm-toggle.v3.ndjson");
const V2: &str = include_str!("fixtures/vm-toggle.v2.ndjson");

fn timeline(text: &str) -> (Timeline, Option<String>) {
    let mut reg = KindRegistry::builtin();
    adv_viz_custom::register_kinds(&mut reg);
    // small keyframe interval so scrubbing replays across segments
    let mut tl = Timeline::new(reg, TimelineConfig { keyframe_every: 8, ..Default::default() });
    let mut answer = None;
    for (n, line) in text.lines().enumerate() {
        match parse_line(line) {
            Line::Message(m) => {
                if let Message::Answer { value, .. } = &m {
                    answer = Some(value.to_string());
                }
                tl.push(&m);
            }
            other => panic!("line {}: not a protocol message: {other:?}", n + 1),
        }
    }
    assert!(tl.errors().is_empty(), "viz errors: {:?}", tl.errors());
    (tl, answer)
}

#[test]
fn fixture_parses_and_replays() {
    let (tl, answer) = timeline(V3);
    assert!(answer.unwrap().contains('7'));
    // start + 37 steps + halted
    assert_eq!(tl.len(), 39);
    assert_eq!(tl.frame_label(0), Some("start"));
    assert_eq!(tl.frame_label(38), Some("halted"));

    let live = tl.live();
    let s = live.state_as::<AsmState>("vm").expect("asm state");
    assert!(s.halted());
    assert_eq!(s.steps(), 37);
    assert_eq!(s.pc(), 14);
    assert_eq!(s.register("a"), Some(7));
    assert_eq!(s.output_text(), "3,5,6");
    // tgl 2 at line 9 toggled `jnz 1 3` into `cpy 1 3`, which then was skipped (marked bad)
    let l = s.line(11).unwrap();
    assert!(l.is_modified());
    assert_eq!((l.text(), l.original(), l.mark()), ("cpy 1 3", "jnz 1 3", Some("bad")));
    assert_eq!(s.modified_count(), 1);
    // heat: the inner loop ran most
    assert_eq!(s.max_count(), s.exec_count(3));
    assert_eq!(s.counts().iter().sum::<u64>(), 37);

    // scrub: frame 0 is the fresh program, a middle frame has partial state
    let s0 = tl.scene_at(0).unwrap();
    let a0 = s0.state_as::<AsmState>("vm").unwrap();
    assert_eq!((a0.pc(), a0.steps(), a0.modified_count()), (0, 0, 0));
    let s9 = tl.scene_at(9).unwrap();
    let a9 = s9.state_as::<AsmState>("vm").unwrap();
    assert_eq!(a9.steps(), 9);
    assert!(!a9.halted());
}

#[test]
fn example_manifest_is_valid() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../solutions/examples/vm-toggle/adv.toml");
    let m = adv_core::manifest::Manifest::load(&path).unwrap();
    assert_eq!(m.name, "vm-toggle-example");
    let parts: Vec<String> = m.parts().iter().map(|p| p.to_string()).collect();
    assert_eq!(parts, ["aoc/2015/25#1", "aoc/2015/25#2"]);
}

#[test]
fn verbosity_2_and_3_agree() {
    let (t3, _) = timeline(V3);
    let (t2, _) = timeline(V2);
    assert_eq!(t2.len(), t3.len());
    for i in [0, 5, 20, 31, 38] {
        let a = t2.scene_at(i).unwrap();
        let b = t3.scene_at(i).unwrap();
        assert_eq!(
            a.state_as::<AsmState>("vm").unwrap().to_json(),
            b.state_as::<AsmState>("vm").unwrap().to_json(),
            "frame {i}"
        );
    }
}

#[cfg(feature = "tui")]
#[test]
fn final_scene_renders_in_tui() {
    use adv_viz_tui::{TuiCtx, TuiRegistry};
    use ratatui::buffer::Buffer;
    use ratatui::layout::Rect;
    use std::collections::BTreeMap;

    let (tl, _) = timeline(V3);
    let mut reg = TuiRegistry::builtin();
    adv_viz_custom::register_tui(&mut reg);
    let area = Rect::new(0, 0, 100, 20);
    let render = |scene: &adv_viz::Scene| {
        let mut buf = Buffer::empty(area);
        let mut ctxs = BTreeMap::<String, TuiCtx>::new();
        reg.render_scene(scene, area, &mut buf, &mut ctxs);
        (0..area.height).map(|y| (0..area.width).map(|x| buf[(x, y)].symbol()).collect::<String>()).collect::<Vec<_>>()
    };
    let rows = render(tl.live());
    let all = rows.join("\n");
    assert!(all.contains("toggle VM · asm"), "{all}");
    assert!(all.contains("~ cpy 1 3  (was: jnz 1 3)"), "{all}");
    assert!(all.contains("HALTED") && all.contains("step 37"), "{all}");
    assert!(all.contains("registers"), "{all}");
    assert!(!all.contains('▶'), "pc left the program: {all}");

    // A mid-run frame shows the pc marker and the jump arrow of `jnz c -2`.
    let mid = (0..tl.len()).find(|&i| tl.scene_at(i).unwrap().state_as::<AsmState>("vm").unwrap().pc() == 5).unwrap();
    let rows = render(&tl.scene_at(mid).unwrap());
    let all = rows.join("\n");
    assert!(all.contains('▶') && all.contains('►'), "{all}");
}
