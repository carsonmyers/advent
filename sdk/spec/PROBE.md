# sdk/spec — the protocol probe

The probe is a small, fixed solution program that every language writes once. `cargo xtask
lang-check <lang>` runs it through adv's real runner, at the same depth as a user solution, and
checks the output against [`probe.json`](probe.json). The probe tests the parts of an SDK that the
kit conformance runner ([`GUIDE.md`](GUIDE.md)) cannot see: the template's import wiring, the
`run(part1, part2)` entry point, flag/env parsing, NDJSON encoding, verbosity gating, error
reporting and, from tier 2, views.

The wire protocol itself is [`crates/adv-protocol/GUIDE.md`](../../crates/adv-protocol/GUIDE.md).

## Where it lives
- `sdk/<lang>/probe/<main>.tmpl`, where `<main>` is the `main` field of `sdk/<lang>/lang.toml`.
- `lang-check` scaffolds `templates/<lang>` into `solutions/lang-dev/<lang>/a/b/probe/`, renders
  the probe with the same placeholders as the template (`{{sdk_rel}}` etc.), writes it over the
  template's main file, and then builds and runs it with the template's `adv.toml`. So the probe
  must import the SDK and `lib/<lang>` **exactly the way the template's main does**.

## Required behavior
Write it with your SDK's normal API, as a user would. Don't special-case the probe in the SDK.

**Part 1**
1. Split the input into lines the way the kit's `lines` does ([`KIT.md`](KIT.md)): split on
   `\n`, strip one trailing `\r` from each line, and drop trailing empty lines. So `"a\nb\n"` and
   `"a\nb"` both give 2 lines, and `""` gives 0. Use the SDK's or kit's `lines` if it has one, or
   a few lines of code in the probe at tier 1.
2. If the first line is `FAIL`, fail the way a user's solution fails: raise/throw/panic/return an
   error whose message contains `probe failure`. The SDK must turn that into an `error` message
   and a non-zero exit code (convention: `1` error, `2` usage, `3` not implemented).
3. `log` (info level) the text `lines=<n>`.
4. Report the watched value `lines` = `<n>` (a JSON number).
5. Call a helper from `lib/<lang>` and log `lib=<result>`, where the result is `6`. For example,
   `sum([1, 2, 3])`, or `digits(123)` summed: any helper of the shipped `lib/<lang>` will do.
   This proves the template's user-library wiring.
6. **Tier 2 and up only:** create a grid view with id `probe`, title `Probe`, from the rows
   `["#..", "..#"]`. Then set cell `(x=1, y=0)` to `@` and call `frame("f1")`.
7. Return `<n>` (as a number) as the answer.

**Part 2**
1. Log, and then return as the answer, this exact string (shown here as a JSON string literal):
   `"tab\there \"quoted\" back\\slash ✓ é"`. It contains a tab, double quotes, a backslash and
   non-ASCII characters, so it tests JSON string escaping and UTF-8 output.

## What is checked (`probe.json`)
Each case gives `part`, `verbosity`, `input` and an `expect` block. Optional fields:
`tier` (minimum tier, default 1), `mode` (`ndjson` through the runner by default; `plain` runs
the manifest's command by hand with only `--part N`, like `prog < input.txt`), `env` (extra
environment that **conflicts** with the flags, to check that flags win), and `extra_args` (unknown
flags placed before the companion's flags, which must be ignored).

`expect` may contain:
| key | meaning |
|---|---|
| `answer` | the resolved answer (last `answer` message, else last non-empty plain line, trimmed) |
| `success` | `true`: exit 0. `false`: non-zero exit |
| `hello` | an `hello` message with `protocol: 1` was sent, whose `sdk` starts with `<language id>/` (guests name themselves, not their host) |
| `logs` | each string must equal the `msg` of some `log` message |
| `values` | each `{name: value}` must appear as a `value` message |
| `error_contains` | some `error` message's `msg` contains this text |
| `absent` | none of these message kinds (`log`, `value`, `view`, `snapshot`, `patch`, `frame`, ...) appear |
| `present` | each of these message kinds appears at least once |
| `grid` | `{id: rows}`: after the whole stream is replayed through adv's own viz timeline (the same code the TUI/GUI use), the grid view's rows are exactly these. A full T2 SDK (snapshots at frames) and a T2-lite SDK (every patch) must both pass. |
| `plain_only` | `mode = plain` only: stdout contains no `{"$adv"` line |

The template's own stub main is also checked: built from a fresh scaffold, part 1 with the input
`x\ny\nz\n` must answer `3`.
