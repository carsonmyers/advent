# adv-protocol — guide

**Purpose:** this crate is the wire contract between the companion (`adv`, `adv-gui`) and solution
programs written in any language. It has no dependencies on the rest of the workspace. The Rust
SDK (`adv-sdk`) uses it directly, and the other SDKs reimplement it from this document.

## Module map
| module | key items |
|---|---|
| [`src/invocation.rs`](src/invocation.rs) | `Invocation` (flags + `ADV_*` env), `Format`, `InputKind`, `Invocation::parse`, `to_args`, `to_env` |
| [`src/message.rs`](src/message.rs) | `Message` (tagged by `"$adv"`), `LogLevel`, `LayoutNode`, `SplitDir` |
| [`src/views.rs`](src/views.rs) | per-primitive `*Props` / `*Data` / `*Op` schemas, plus the `kinds` and `styles` name constants |
| [`src/codec.rs`](src/codec.rs) | `parse_line`, `encode`, `Line`, `OutputCollector` (answer resolution) |

## The protocol in one page

### Invocation
```
<run command> --event aoc --year 2025 --day 3 --part 1 --verbosity 2 --format ndjson --input sample
```
- The same values are also set as `ADV_EVENT`, `ADV_YEAR`, `ADV_DAY`, `ADV_PART`, `ADV_VERBOSITY`, `ADV_FORMAT` and `ADV_INPUT`. Flags win over env vars, and unknown flags must be ignored. `--year`/`--day` default to `0` (unknown) so a solution can be run by hand (`prog < input.txt`); the companion always passes them.
- **The puzzle input is on stdin.** The companion always uses `--format ndjson`. When a human runs a solution by hand, the defaults are `plain` and verbosity 0, so the solution just prints its answer.

### Output
- stdout is read line by line.
- A line that is a JSON object with a `"$adv"` key is a **message**. Every other line is plain text and is shown as a log.
- stderr is captured as a log.
- **Answer resolution:** the last `answer` message wins. If there is none, the last non-empty plain line is used, trimmed. So `print(answer)` is a complete, valid solution.

| message | fields | meaning |
|---|---|---|
| `hello` | `protocol`, `sdk?` | optional handshake |
| `log` | `level?` (trace…error, default info), `msg` | log line |
| `progress` | `done`, `total?`, `label?` | progress bar |
| `value` | `name`, `value` (any JSON) | watched scalar |
| `view` | `id`, `kind`, `title?`, `props?` | declare or reset a view |
| `snapshot` | `id`, `data` | replace the view's state |
| `patch` | `id`, `ops: [{"op": …}]` | incremental update |
| `frame` | `label?` | step boundary for the timeline |
| `layout` | `root`: `{"view": id}` \| `{"split": "h"\|"v", "children": [...], "weights?": [...]}` | arrange views |
| `answer` | `value` (string) | the answer |
| `error` | `msg` | error report |

### Verbosity levels
- `0`: answer only.
- `1`: adds `log`, `progress` and `value`.
- `2`: adds views, with snapshots at frames.
- `3`: adds every patch.

The SDKs gate their output on the level, so a solution can call view methods unconditionally.

### View primitives
Each primitive's props, snapshot data and patch ops are defined in `views.rs`:
- `text`
- `grid` (`rows: [str]` or `cells: [[str]]`; ops `set`, `set_many`, `fill`, `resize`, `highlight`, `clear_highlight`, `marker`, `clear_markers`)
- `array`
- `map`
- `tree`
- `graph`
- `code` (listing + `pc`, for assembly-style puzzles)
- `memory`
- `series`

Any other `kind` is a custom kind (see `adv-viz-custom`). It travels as opaque JSON and falls back to a JSON view if no renderer is registered.

**Styles** are named (`current`, `frontier`, `visited`, `path`, `good`, `bad`, `dim`) or `#rrggbb`. Unknown names hash to a stable color. Highlights stay until they are cleared.

### Example session
```
{"$adv":"hello","protocol":1,"sdk":"python/0.1"}
{"$adv":"view","id":"map","kind":"grid","title":"Map","props":{"palette":{"#":"#666666"}}}
{"$adv":"snapshot","id":"map","data":{"rows":["#..","..#"]}}
{"$adv":"patch","id":"map","ops":[{"op":"highlight","cells":[[1,0]],"style":"frontier"}]}
{"$adv":"frame","label":"step 1"}
{"$adv":"answer","value":"42"}
```

## Extension points
- **New message type:** add a variant to `Message`, a round-trip test, and handling in `adv-viz` (`Scene::apply`) and the SDKs. Bump `PROTOCOL_VERSION` only for incompatible changes.
- **New primitive:** add its schema types to `views.rs` and its name to `kinds::ALL`, then implement it in `adv-viz` and in both renderer crates.

## Testing
`cargo test -p adv-protocol` covers round-trips of every variant, wire-format stability, the plain/invalid-line rules, answer resolution, and invocation parsing (flags, `=` syntax, env fallback, errors).

## Known limitations / TODO
- There is no bidirectional channel. Stdin carries only the input, so step-by-step control (pause or step from the UI) is not possible. A future protocol version could add a control pipe.
