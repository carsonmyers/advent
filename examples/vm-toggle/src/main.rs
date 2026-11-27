//! vm-toggle: the worked example of the custom `asm` view kind (aoc 2015 day 25 is only a
//! placeholder id; see README.md).
//!
//! An invented tiny assembly language with four registers `a`..`d` (all start at 0):
//!
//! | instr | effect |
//! |---|---|
//! | `cpy x r` | `r = x` (x is an integer or a register) |
//! | `inc r` / `dec r` | `r += 1` / `r -= 1` |
//! | `jnz x y` | if `x != 0`, jump by `y` lines (relative; y may be a register) |
//! | `tgl x` | toggle the instruction at `pc + x`: `inc`↔`dec`, `tgl`/`out`→`inc`, `jnz`↔`cpy` |
//! | `out x` | print `x` |
//!
//! An instruction that became invalid through toggling (e.g. `cpy 1 3`) is skipped. The program
//! halts when the pc leaves it. Part 1 is register `a` at the halt, part 2 the number of
//! executed instructions.
//!
//! Run by the companion, or by hand: `cargo run --release -- --part 1 < sample.txt`, or with the
//! visualization: `... --format ndjson --verbosity 3 < sample.txt`.

use adv_sdk::prelude::*;
use adv_sdk::CustomView;
#[allow(unused_imports)]
use adv_user::*;
use serde_json::{Map, Value, json};

/// Guard against runaway programs.
const MAX_STEPS: u64 = 50_000_000;

#[derive(Debug, Clone)]
struct Instr {
    op: String,
    args: Vec<String>,
}

fn parse(inp: &Input) -> Vec<Instr> {
    inp.lines()
        .iter()
        .filter(|l| !l.trim().is_empty())
        .map(|l| {
            let mut w = l.split_whitespace();
            Instr { op: w.next().unwrap_or("").to_string(), args: w.map(str::to_string).collect() }
        })
        .collect()
}

const REGS: [&str; 4] = ["a", "b", "c", "d"];

fn reg(s: &str) -> Option<usize> {
    REGS.iter().position(|r| *r == s)
}

/// What one instruction did besides changing registers and the pc.
#[derive(Default)]
struct Effect {
    /// Line toggled by `tgl`.
    edit: Option<usize>,
    out: Option<i64>,
    /// The instruction was invalid and skipped.
    skipped: bool,
}

struct Vm {
    prog: Vec<Instr>,
    regs: [i64; 4],
    pc: i64,
    steps: u64,
}

impl Vm {
    fn val(&self, s: &str) -> i64 {
        reg(s).map(|r| self.regs[r]).unwrap_or_else(|| s.parse().unwrap_or_else(|_| panic!("bad operand {s:?}")))
    }

    fn running(&self) -> bool {
        self.pc >= 0 && (self.pc as usize) < self.prog.len()
    }

    /// Execute the instruction at pc.
    fn exec(&mut self) -> Effect {
        let i = self.prog[self.pc as usize].clone();
        let a = |k: usize| i.args.get(k).map(String::as_str).unwrap_or("");
        let mut fx = Effect::default();
        let mut next = self.pc + 1;
        match (i.op.as_str(), i.args.len()) {
            ("cpy", 2) => match reg(a(1)) {
                Some(r) => self.regs[r] = self.val(a(0)),
                None => fx.skipped = true,
            },
            ("inc", 1) | ("dec", 1) => match reg(a(0)) {
                Some(r) => self.regs[r] += if i.op == "inc" { 1 } else { -1 },
                None => fx.skipped = true,
            },
            ("jnz", 2) => {
                if self.val(a(0)) != 0 {
                    next = self.pc + self.val(a(1));
                }
            }
            ("tgl", 1) => {
                let t = self.pc + self.val(a(0));
                if t >= 0 && (t as usize) < self.prog.len() {
                    let line = &mut self.prog[t as usize];
                    line.op = match (line.op.as_str(), line.args.len()) {
                        ("inc", 1) => "dec",
                        (_, 1) => "inc",
                        ("jnz", 2) => "cpy",
                        (_, 2) => "jnz",
                        (op, _) => op,
                    }
                    .to_string();
                    fx.edit = Some(t as usize);
                }
            }
            ("out", 1) => fx.out = Some(self.val(a(0))),
            _ => fx.skipped = true,
        }
        self.pc = next;
        self.steps += 1;
        fx
    }
}

/// A numeric operand travels as a JSON number, a register name as a string.
fn arg_json(s: &str) -> Value {
    s.parse::<i64>().map_or_else(|_| json!(s), |v| json!(v))
}

fn run_vm(inp: &Input, ctx: &mut Ctx) -> Vm {
    let mut vm = Vm { prog: parse(inp), regs: [0; 4], pc: 0, steps: 0 };
    // The custom `asm` view (crates/adv-viz-custom). Props: register order, radix, arrows.
    let view: CustomView =
        ctx.custom("asm", "vm", json!({"registers": REGS, "radix": 10, "arrows": true})).title("toggle VM");
    if view.enabled() {
        let program: Vec<Value> =
            vm.prog.iter().map(|i| json!({"op": i.op, "args": i.args.iter().map(|a| arg_json(a)).collect::<Vec<_>>()})).collect();
        view.snapshot(json!({"program": program, "pc": 0, "registers": {"a": 0, "b": 0, "c": 0, "d": 0}}));
        ctx.frame("start");
    }
    while vm.running() {
        if vm.steps >= MAX_STEPS {
            panic!("no halt after {MAX_STEPS} steps");
        }
        let before = vm.regs;
        let executed = vm.pc as usize;
        let fx = vm.exec();
        if view.enabled() {
            // Order: step (with the changed registers), then its effects, then the frame.
            let mut changed = Map::new();
            for (k, name) in REGS.iter().enumerate() {
                if vm.regs[k] != before[k] {
                    changed.insert(name.to_string(), json!(vm.regs[k]));
                }
            }
            view.op(json!({"op": "step", "pc": vm.pc, "regs": changed}));
            if fx.skipped {
                view.op(json!({"op": "mark", "line": executed, "style": "bad"}));
            }
            if let Some(line) = fx.edit {
                view.op(json!({"op": "edit", "line": line, "opcode": vm.prog[line].op}));
            }
            if let Some(v) = fx.out {
                view.op(json!({"op": "out", "value": v}));
            }
            ctx.frame_with(|| format!("step {}", vm.steps));
        }
        if let Some(v) = fx.out {
            ctx.log(format_args!("out {v}"));
        }
    }
    if view.enabled() {
        view.op(json!({"op": "halt", "reason": format!("pc {} left the program", vm.pc)}));
        ctx.frame("halted");
    }
    ctx.value("steps", vm.steps);
    vm
}

fn part1(inp: &Input, ctx: &mut Ctx) -> i64 {
    run_vm(inp, ctx).regs[0]
}

fn part2(inp: &Input, ctx: &mut Ctx) -> u64 {
    run_vm(inp, ctx).steps
}

fn main() {
    run(part1, part2);
}
