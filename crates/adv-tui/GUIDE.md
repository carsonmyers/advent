# adv-tui — guide
**Purpose / where it fits:** the terminal UI that `adv` starts when it is run without a verb
(`apps/adv/src/main.rs` → [`adv_tui::run`](src/lib.rs:45)). It is a ratatui 0.30 / crossterm 0.29
front end over the [`adv-app`](../adv-app/GUIDE.md) engine (`AppCore`). Scenes are drawn by
[`adv-viz-tui`](../adv-viz-tui/GUIDE.md), and custom kinds are registered through
`adv_viz_custom::{register_kinds, register_tui}`.

```
┌ ◂ 2025 ▸  3★ ───────────────────────┐┌─────────────────────────────────────────────────────┐
│›01 ★★ Secret Entrance ● · p2 · fast ✓││ 2025 01 Secret Entrance ●   2025 02                  │  tabs (open sessions)
│ 02 ★☆ Gift Shop · p2 · 2 solutions ▾ ││ 1 Description   2 Output   3 Log   4 Runs            │  sub-views
│      fast · rust ✓                   ││ part 2/2  │ fast (rust) │  sample 1   real          │  run selector
│      slow · python ✗                 ││ ✓ PASS  answer 6  12ms                               │  run status
│ 03 ☆☆ Lobby · p1 · (no solution)     ││ ┌ Accumulator · text ─────────────────────────────┐  │
│ 04 locked                            ││ │ total=6                                          │  │  scene
│                                      ││ └──────────────────────────────────────────────────┘  │
│                                      ││ ⏸ 3/3 ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━● step 2  │  TimelineBar
└ Advent of Code ──────────────────────┘└─────────────────────────────────────────────────────┘
 latest Notice/Error │ key hints
```

## Module map
| file | key items |
|---|---|
| [src/lib.rs](src/lib.rs) | `TuiOptions`, `run` ([:45](src/lib.rs:45)), `new_app` ([:54](src/lib.rs:54)), `apply_effects` ([:74](src/lib.rs:74)), `run_with_core` (the event loop, [:87](src/lib.rs:87)), `edit_external` ($EDITOR suspend/resume), `TermGuard` (raw mode, alternate screen, mouse capture, panic hook) |
| [src/app.rs](src/app.rs) | `View`, `Focus`, `Effect`, `Action`, `RunSummary`, `TabSnapshot`, `TabState` (selector, `shown_part`, scrub, per-view `TuiCtx`s, scrolls), `App` (`sync`, `on_event`, `open_puzzle`, `set_tree`, `rebuild_list`, `set_year`, `set_tab_ids`), `action_for_key`, `update`, `activate` (Enter on a list row), `tick` (playback), `mouse`; the state-machine unit tests |
| [src/ui.rs](src/ui.rs) | `CoreView` (implemented for `AppCore`), `HELP`, `draw`, the list (`draw_list`, `draw_year_title`), pane, per-view and modal renderers, `badge`, `run_status_spans`, `fmt_duration` |
| [src/list.rs](src/list.rs) | the puzzle list over [`adv_app::days`](../adv-app/src/days.rs): `RowKey` (Day / Solution), `Row`, `ListUi` (shown year, user's choice, day rows, expansion, cursor, `rebuild`, `focus`, `neighbour`), `find_part` |
| [src/modal.rs](src/modal.rs) | `Modal` (Help, Confirm, Picker, Scaffold, Login, Sample, Years), `ModalResult` (`Stay`, `Close(effects)`, `Year(set)`), `TextArea`, `SampleForm`, `ScaffoldForm` |
| [src/doc.rs](src/doc.rs) | `render_doc` (puzzle `Doc` → wrapped, styled `Line`s, a port of the CLI's `render.rs`), `line_text` |
| [src/editor.rs](src/editor.rs) | `$VISUAL`/`$EDITOR` sample file format (`format_sample`, `parse_sample`), `editor_from_env`, `spawn_editor` |
| [tests/render.rs](tests/render.rs) | `TestBackend` render tests with a fake `CoreView` |
| [tests/core.rs](tests/core.rs), [tests/bin/fake.rs](tests/bin/fake.rs) | integration test against a real `AppCore`, and its helper solution `adv-tui-fake-solution` |

## Data flow & concurrency model
* **One thread.** The UI thread owns the `App` and borrows the `AppCore`. The engine runs on its own
  thread (see adv-app). No waker is used.
* **Event loop** (`run_with_core`), once per iteration:
  1. execute queued `Effect`s (`core.send`, `core.select_set`, external edits);
  2. redraw **only if `app.dirty`**;
  3. `event::poll(33 ms)`, then drain every ready input event into `update`;
  4. fold `core.drain_events()` into `App::on_event` (pure: it only marks what is stale);
  5. `App::sync(core)` refreshes just the stale parts: the tree (`TreeChanged`), the tab list
     (`open_sessions`), the snapshots of the sessions that changed, and `.adv/state.toml` (after
     submits and tree changes). Each of the first three rebuilds the puzzle list;
  6. `update(Tick(now))` advances playback and requests a redraw every 250 ms while a run is in
     flight, so the elapsed time keeps counting.
* **Pure core.** `update(&mut App, Action)` never touches the engine or the terminal. Keys map to
  semantic actions in `action_for_key(&App, KeyEvent)`, which depends on the modal, the focus and the
  view. Engine writes are queued in `app.effects`. This is what the unit tests drive.
* **Snapshots.** `TabSnapshot::refresh(&PuzzleSession)` copies the small parts of a session:
  description (only when `fetched_at` changes), samples, selection, `has_real_input`, and one
  `RunSummary` per run (verdict, outcome, frame count, frame labels read incrementally, log sizes).
  Large data (scenes, logs) is never copied. `draw` borrows it through `CoreView`, that is
  `core.with_scene` / `core.with_session`, under the session lock, only for the visible window.
* **`draw(frame, &mut App, &dyn CoreView)`** takes `&mut App` (the brief says `&App`) because the
  renderers write render bookkeeping back: clamped scroll offsets, the `TuiCtx` map, the view ids of
  the last scene, the log max scroll, the list offset and the mouse `Hits`.
* **Run selector.** The Output, Log and Runs views show one run, `TabState::current_key()`:
  * **part:** explicit (`t`, Enter on a list row, a run) or the part of the most recently started
    run (`TabState::shown_part`), else 1;
  * **solution:** the session's selection for that part;
  * **input:** explicit (`i`/`I`, a click, Runs view Enter) or automatic: the real run if it is the
    newest, else the first running sample, else the first non-passing sample, else sample 1.
    `r` resets it to automatic and `R` selects real.
* **Timeline follow.** `TabState.scrub == None` means *follow*: the live scene
  (`with_scene(.., None)`) is drawn and the bar sits on the last frame, so a running solution animates
  as frames arrive. Any scrub (`←`/`→`/`[`/`]`/Home/click) pins a frame. `End` returns to following.
  `sync_shown` resets to following when the shown run changes or restarts (new `started_at`).
  Playback (space) steps `SPEEDS[app.speed]` frames per second (default 10, `+`/`-`). From the end
  it restarts at the first available frame, and it stops at the last frame of a finished run.
* **TuiCtx.** There is one map per tab, keyed by view id (so one per (session, view)). Before each
  render the tab's `compact` override (`c`) and the focus flag (`v`, shown only when a scene has
  several views) are applied. Scroll keys add to the focused view's `scroll`, and the renderers clamp
  it.
* **Tabs.** Engine order (`open_sessions`). A tab opened or closed locally is kept or hidden through
  `pending_open`/`pending_close` until the engine has caught up, so tabs never flicker.
* **Auth.** `Event::AuthRequired` opens the Login modal, which shows
  `adv_auth::manual_instructions(event)` and a masked token field and sends `Command::Login`. If
  another modal is open, the login waits until that one closes.
* **Sample editing.** In the Runs view, `e` edits the selected sample and `a` adds one. If `$VISUAL`
  or `$EDITOR` is set, the TUI is suspended (raw mode and alternate screen restored) and the editor
  opens a temp file in the [`editor.rs`](src/editor.rs) format: an `expected:` line, a `---` line,
  then the input. On Windows it runs through `cmd /C`. On a clean exit the TUI resumes and sends
  `SetSample`. If neither variable is set, an in-app editor opens: a multi-line input area plus an
  `expected` field, where Tab switches fields, Ctrl-S saves (or Enter on `expected`) and Esc cancels.
  `x` removes a sample after a confirm. Edited samples are saved with `source = user`; the engine
  seeds the overrides file from the merged samples.
* **Terminal safety.** `TermGuard` restores the terminal on drop, and a panic hook restores it
  before the previous hook prints the panic.

## Puzzle list
The left pane is the simplified list of [`adv_app::days`](../adv-app/GUIDE.md) (see "Simplified
puzzle list" there), held in `App::list` ([`ListUi`](src/list.rs)):
* **One year at a time.** `App::rebuild_list` picks it with
  `days::default_set(tree, preferred, None)`, where `preferred` is the year the user chose in this
  session (`ListUi::chosen`, set by `<`/`>`, the picker or a title click), else the year of
  `TuiOptions.open`. The default set's own fallbacks then apply (newest year with solutions, else
  newest). `today` is passed as `None` (`AppCore` doesn't expose the provider's current puzzle).
  Whenever the shown year changes, `want_set` queues `Effect::SelectSet` (once per year), so its
  progress is fetched.
* **Year switching.** `days::sets` is newest first. `>` / `▸` go to the **newer** year (right =
  forward in time), `<` / `◂` to the older one. The ends don't wrap: a notice says "no newer/older
  year", and the arrow is dimmed. The title is drawn over the top border as ` ◂ 2024 ▸  11★ `, and
  its arrow and label areas are recorded in `Hits` (click ◂/▸ to step, click the year for the
  picker). `y` opens the `Years` modal (year, stars, days with solutions); Enter returns
  `ModalResult::Year(set)`. The event label moved to the bottom border.
* **One row per day** from `days::day_rows(tree, year, override)`. The override is each open tab's
  `TabState::shown_part()` (explicit part, else the latest run's part), so `t` in a tab moves the
  row to that part and back. Without a tab, the row shows the first unsolved part, or the last
  once all are solved. A `Correct` submit moves a tab showing that part on to the next part (and
  so the row).
* **Row format:** `06 ★☆ Guard Gallivant ● · p2 · py-check ✓`: day, stars, title (truncated with
  `…` so the suffix stays visible), `●` if a tab is open, the part (omitted for one-part puzzles),
  then `(no solution)`, the single solution with its badge, or `N solutions ▸`/`▾`. Locked days are
  a dimmed `NN locked`.
* **Expansion.** Only days with several solutions for the shown part expand (→ or Enter), into
  indented rows `name · language ✓`; the selected one (tab selection, else `state.last_solution`)
  is bold. Expansion is remembered per day; days with zero or one solution never expand.
* **Rebuilds.** `rebuild_list` runs after every non-tick `update`, after `set_tree`,
  `set_tab_ids` and session refreshes in `sync`. The cursor stays on the same row key (a vanished
  solution row falls back to its day). It is cheap (one year, ~25 rows).
* **Names.** `Focus::Tree`, `Action::{TreeMove, TreeCollapse, TreeExpand}` and `Hits::tree` kept
  their names (to keep the diff small) and now mean the list pane.

## Key map
| keys | where | action |
|---|---|---|
| `↑`/`↓` `j`/`k`, PgUp/PgDn, Home/End | list | move |
| `→`/`←` `l`/`h` | list | expand / collapse a day with several solutions (→ on an expanded day enters its solutions, ← on a solution goes to its day). No effect on other days |
| Enter | list | day: open the tab, or focus it, at the row's part (locked: notice); if the tab was already open, run that part's samples (a new tab's samples are run by the engine on `Open`); a collapsed multi-solution day also expands. Solution row: open if needed, `PickSolution` (re-runs the samples) |
| `<` / `>` | any | older / newer year (or click `◂` / `▸` in the list title) |
| `y` | any | year picker (or click the year in the list title): ↑↓, Enter show, Esc cancel |
| mouse click / wheel | list | select (click again = Enter) / move |
| Tab / Shift-Tab | any | list → focus pane; pane → next / previous view |
| `1` `2` `3` `4` | any | Description / Output / Log / Runs (focuses the pane) |
| Esc | any | focus the list |
| Ctrl-← / Ctrl-→ | any | previous / next tab (or click a tab) |
| `w` | any | close the tab |
| Enter, `r` | pane | run the samples of the selected part |
| `R` | any | run the real input (explicit, no confirm) |
| `S` | any | submit the latest real answer → confirm modal (`y`/Enter submits, `n`/Esc/`q` cancels) |
| `p` | any | solution picker (when there are several) |
| `t`, `i`/`I` | any | switch part / next or previous input (or click the selector) |
| `f` | any | fetch (the list's day when the list is focused, else the tab's) |
| `n` | any | scaffold modal: template (←/→), name, year/day (default: the selection), parts |
| `←`/`→`, `[`/`]` | Output | scrub one frame (click the bar to seek) |
| Home / End | Output | first frame / follow live |
| space, `+`/`-` | any | play/pause, speed (1–60 fps) |
| `c` | any | toggle compact grids (`TuiCtx.compact`) for the tab |
| `v` | any | focus the next view of the scene (scroll target) |
| `↑`/`↓` PgUp/PgDn, Shift-←/→, wheel | Output | scroll the focused view |
| `↑`/`↓` PgUp/PgDn Home/End, wheel | Description/Log | scroll (Log follows the tail until you scroll up; End resumes) |
| `↑`/`↓`, Enter, `e`/`a`/`x` | Runs | select a row, run that sample (or real), edit/add/remove a sample |
| `?` | any | help overlay |
| `q`, Ctrl-C | any | quit |

While a modal is open it receives every key, so `q` cancels instead of quitting.

## Extension points
### Add a keybinding
1. Add a variant to `Action` ([src/app.rs](src/app.rs:83)) if no existing one fits.
2. Map the key in `action_for_key`: the global `match` for every context, or the list or per-view
   `match` for one context.
3. Handle the action in `update`. Change only `App` state and push `Effect`s, and never call the
   engine directly.
4. Add the key to `HELP` ([src/ui.rs](src/ui.rs:41)), to the status hints in `draw_status` if it
   matters, and to the key map above.
5. Add a unit test in `app.rs` (`key → update → state/effects`).

### Add a sub-view
1. Add a variant to `View` and to `View::ALL`. Digits `1`–`n` map by position, so extend the
   `'1'..='4'` range in `action_for_key`.
2. Add a `draw_<view>` in `ui.rs` and dispatch it in `draw_pane`. Keep its persistent UI state
   (scroll, cursor) in `TabState`, clamp the scroll in the renderer and write it back.
3. Add its keys in the per-view `match` of `action_for_key`, and its scroll case in `scroll`, the
   `ScrollTop` handler and the `ScrollBottom` handler.
4. Add a `TestBackend` test in `tests/render.rs`.

### Other
* **Custom view kinds** come in through `adv_viz_custom::register_kinds` (passed as
  `AppOptions.kinds`) and `register_tui` (in `new_app`). Nothing in this crate needs to change.
* **Another provider:** `run_with_core` and `new_app` accept any `AppCore`, and labels and parts per
  puzzle come from it.

## Testing
`cargo test -p adv-tui` (about 3 s) and `cargo clippy -p adv-tui --all-targets` (clean).
* **Unit tests (19).**
  * State machine ([src/app.rs](src/app.rs)): one year only (newest with solutions, or the year
    of `TuiOptions.open`) and its `select_set`; `<`/`>` stepping (ends give a notice, the choice
    survives tree rebuilds, works from the pane), the `y` picker (items, Enter, Esc); the row's
    part (part 2 after part 1 is solved, the tab's `t` overriding it back to part 1, a `Correct`
    submit moving tab and row to part 2, Enter on an open day running the row's part);
    single-solution days never expanding, locked notice; multi-solution days expanding, →/↓ into
    solutions, Enter → `Open` + `PickSolution`, ←/← back and collapse; mouse on the title arrows,
    the year label and rows; tab reconcile with pending open/close, Ctrl-←/→, Tab/BackTab/digits/Esc; scrub,
    follow, End, play at 10 fps with synthetic `Tick`s, stop at the end, speed, reset on restart; the
    real run auto-selected, submit with no answer → hint, submit confirm cancel/`q`/accept → the exact
    `Submit` command; picker → `PickSolution`; scaffold defaults from the selection → `Scaffold`;
    `AuthRequired` deferred behind Help → Login → `Login { token }`; the in-app sample editor →
    `SetSample`, `$EDITOR` → `EditExternal`, remove confirm, the real row → `RunReal`; compact
    toggle, per-view scroll and focus cycling, log follow; help and quit.
  * Other modules: textarea and scaffold validation (`modal.rs`), the editor file round trip
    (`editor.rs`), doc wrapping and styles (`doc.rs`).
* **Render tests (9, [tests/render.rs](tests/render.rs)).** Main layout (year title, day row with
  the tab's part override, locked, no part rows, tab and view bars, status hints, hits); the list
  (one year, `p2` after part 1 solved, `(no solution)`, `N solutions ▸`/`▾` and indented solution
  rows, another year with an inline single solution, the year picker); long titles truncated so
  the solution stays visible; the Output tab with the scene, PASS status, answer,
  duration and `TimelineBar` (counter and label), plus scrubbing redrawing frame 1; the help overlay;
  Description (doc and "Part 2 is locked"), Log (build, stdout, stderr), Runs (rows, real row, known
  state); the submit confirm and the masked login; tiny terminals don't panic.
* **Integration (1, [tests/core.rs](tests/core.rs)).** A real `AppCore` (`start_with_services`,
  fake provider and credential store) over a temp project whose solution is
  `adv-tui-fake-solution`. It opens day 1 via `TuiOptions.open`, steps the loop without a terminal
  (`apply_effects` → `drain_events` → `sync` → `Tick`) until the eager sample run passes, renders,
  and asserts the `✓ PASS` status, the answer, the list row's badge, the `Accumulator` scene and the
  timeline. It then scrubs through the engine's scene cache, checks the Log view, and re-runs with
  `r` (the scrubber goes back to following).
* The helper bin is a plain `[[bin]]` (`test = false`), as in adv-app.

## Known limitations / TODO
* The interactive loop (`run_with_core`, `TermGuard`, `$EDITOR` suspend/resume, real mouse and
  Ctrl-arrow delivery) is not covered by automated tests and was not exercised manually in this WP.
  Everything behind it (`update`, `draw`, `sync`) is.
* Mouse wheel over the Output view scrolls the *focused* scene view, not the one under the pointer
  (`render_scene` does not report per-view areas).
* Widths are counted in chars (titles, tab labels, doc wrapping). Wide CJK or emoji text may misalign.
* The panic hook installed by `TermGuard` stays installed after `run` returns (it only restores the
  terminal, which is harmless).
* The Runs view's "known" state reads `.adv/state.toml`, which the engine writes about 150 ms after a
  change (debounced), so it can lag one refresh behind a submit.
* Opening a day that isn't open yet only sends `Open`. The engine's eager run picks its part (the
  first unsolved part with a selection), and the row's part is selected in the view; they can
  differ, e.g. when the row's part has no solution yet.
* The year picker has no scrolling; with more years than terminal rows the bottom ones are cut.
* `today` isn't known to the TUI (`AppCore` has no accessor for `Provider::current`), so the
  default year in December is the newest year with solutions, not necessarily the running one.
* Switching tabs (Ctrl-←/→) to a puzzle of another year doesn't switch the list's year.
* No "open in browser" key (`core.web_url` exists) and no Cancel key (`Command::Cancel`). Both are
  easy additions using the keybinding recipe above.

## List cursor styling
The cursor row is marked three ways so it stays visible on any terminal:
- **A `›` in a one-column gutter.** This survives even `NO_COLOR`, where crossterm drops colours and most attributes.
- **Reverse video + bold** when the list is focused.
- **Underline** when it isn't.

The style is patched into every span, because a span's own style overrides a line-level style. An earlier dark RGB
background was invisible in Windows Terminal's default scheme. The test `tree_cursor_is_reverse_video` covers this.
