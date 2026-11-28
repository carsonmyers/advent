# adv-gui — guide
**Purpose / where it fits:** the egui desktop front end (eframe 0.37 + egui_dock 0.22). It is a thin
UI over [`adv_app::AppCore`](../../crates/adv-app/GUIDE.md): it sends `Command`s, drains `Event`s once
per frame and reads the tree/sessions through short locks. Scenes are drawn by
[`adv-viz-egui`](../../crates/adv-viz-egui/GUIDE.md) (`scene_ui`, `timeline_ui`); custom kinds
come from `adv_viz_custom::{register_kinds, register_egui}`.

The crate is a library plus a binary: `src/main.rs` only creates the window, and everything else is
in the library so the headless smoke test can drive it.

## UI tour
- **Top bar:** `adv` with the provider's name, **⟳ Refresh** (`Command::Refresh`, which also reloads the
  configuration), **📂 Open folder…** (an `rfd` folder picker, then `Command::AddSolutions`), **⚙ Config**
  (the configuration window), the auth status (token found / logged in as … / not logged in), **Login…**,
  and a theme toggle (persisted).
- **Configuration window** ([`config_window.rs`](src/config_window.rs), a resizable, scrolling `egui::Window`).
  It holds its own `Project` clone, re-read after each edit and on **⟳ Reload**.
  - **Files:** one block per level (local, user, system). Each shows its path, whether the file exists or is
    read-only, and buttons: **Create** (`create_level_file`: header plus every key commented out) for a missing
    file, otherwise **Open** (`open::that_detached`), **Open with…** (Windows) / **Open in text editor** (macOS),
    **Show in folder**, then **Terminal** (in the file's folder, when it exists). Unknown keys are warned about.
  - **Settings in effect:** every `CONFIG_KEYS` entry with its origin level and value (read-only).
  - **Solution directories:** every level's `solution_roots` entries (`[level, overridden, missing]`) with
    **Remove**, and **Add folder…** (`rfd`) with a level combo (writable levels only).
  - **Remembered solutions** (workspace only) with **Forget** (`Command::ForgetSolution`).
  - An edit is written at once through the adv-core API, and the workspace then sends `Command::ReloadConfig`.
- **"No solutions in this folder"** (`EmptyFolderDialog`, on `Event::NoSolutionsFound`):
  **Add as solution directory** in a chosen level (`add_solution_dir`, then `ReloadConfig`), **New solution
  here…** (the scaffold dialog with this location; an empty folder becomes the solution folder itself), or
  **Cancel**.
- **Desktop integration** ([`os.rs`](src/os.rs)): pure builders return candidate `Launch`es per `Platform`, and
  `run_first` starts the first that works. Open with: `rundll32 shell32.dll,OpenAs_RunDLL` (Windows), `open -t`
  (macOS), none on Linux. Show in folder: `explorer /select,"…"`, `open -R`, or `dbus-send … FileManager1.ShowItems`
  falling back to `xdg-open <parent>`. Terminal: `wt -d`, then PowerShell or cmd in a new console (Windows);
  `open -a Terminal` (macOS); `$TERMINAL`, then the usual emulators with the folder as working directory (Unix).
- **Left panel, the puzzle list** (built from the shared view-model
  [`adv_app::days`](../../crates/adv-app/GUIDE.md), one year at a time):
  - **Year picker** at the top: **◀** (older year), a combo showing `2024 · 11★` whose entries read
    `2024 · 11★ · 5 with solutions` (from `days::sets`), and **▶** (newer year). The first year shown is
    `days::default_set(tree, persisted, None)`: the persisted year if it still exists, else the newest
    year with solutions, else the newest. Changing the year calls `core.select_set` (fetches progress) and
    is persisted (`adv.year`).
  - **Progress status** (`TreeSet.progress`, driven by the engine):
    - Unknown stars (`None`) are never shown as zero. The combo and its entries read `2024 · ?★`, and the
      day's stars column shows a dim `?`. A known zero stays `☆☆` (and `0★` for the year).
    - `Loading`: a small spinner replaces the ⟳ button, dropdown entries get ` · …`, and days with unknown
      stars show a spinner in their stars column. Cached stars stay visible during the refresh. While the
      shown year loads, the picker calls `request_repaint_after(100 ms)`. `egui::Spinner` also repaints itself,
      and the engine's waker repaints when the fetch lands.
    - `Failed(msg)`: a ⚠ after the picker, with `msg` as its tooltip (and ` · ⚠` plus the tooltip on the
      dropdown entry). Cached stars still show.
  - **⟳ (per-year refresh)** after ▶: sends `Command::RefreshSet(year)` for the shown year. Its tooltip is
    "Check for new challenges and refresh stars for 2024", with "updated 3 h ago" (from `TreeSet.fetched_at`,
    `list::relative_time`) or "never updated" below it. The top-bar **⟳ Refresh** is unchanged (`Command::Refresh`).
  - **One row per day** (`days::day_rows`): stars (`★☆`, `?`, a spinner, or `🔒` when locked; see
    `list::stars_view`), a part chip (`part 2`, green once that part is solved), the label, then:
    - **Read vs unread:** a downloaded day reads `Day 1: Title`. An unlocked day whose description was never
      downloaded (`downloaded == false`) is *unread*. Its label is just `Day 1` (no title is known, and any
      stale title is ignored), drawn italic and strong (brighter), followed by a blue `new` pill. Both have the
      tooltip "not read yet: open it to download the description". Opening the day downloads the description, and
      the row becomes a normal read row. Locked days are never "unread"; they stay dimmed.
    - one solution: `name (language)` and its PASS/FAIL badge inline. The row never expands.
    - no solution: `no solution`.
    - several solutions: the row is collapsible (open by default) and says `N solutions`. Its body lists
      them with badges, the selected one highlighted. Clicking one opens the puzzle and sends `PickSolution`.
  - The row shows the day's *current part*: part 1 until it is solved, then part 2. When the day's tab is
    open, the row follows the part shown there (`TabState::list_part`), so picking part 1 in the tab's part
    selector takes the row back to part 1.
  - Locked days are dimmed and not clickable. Clicking a day opens or focuses its tab. Right-clicking a
    day shows **Open** and **New solution…** (for the row's part), which opens the scaffold dialog.
- **Dock:** one tab per `core.open_sessions()` entry. Tabs can be dragged and split. Closing a tab sends `Close`.
  Each tab has:
  - **Header:** the title, a **puzzle page ↗** link (`core.web_url`), **Fetch**, the part selector (✔ =
    solved; the tab follows the day's current part, so it moves on to part 2 once part 1 is solved, until
    the user picks a part here), a solution combo (with *New solution…*), the **Description**/**Log** toggles, the
    session's `last_error` and the accepted answer.
  - **Description:** a resizable left panel. The `Doc` is rendered with `LayoutJob`s: headings, em (yellow/amber),
    code and code-em on the code background, code blocks in a frame, and links via `hyperlink_to`.
  - **Samples** ([src/sample_rows.rs](src/sample_rows.rs)): a collapsible list of the current part's samples,
    edited inline. Each row is `#n │ input │ expected │ ✎ │ ▶ │ badge + answer │ 🗑`:
    - The input is a single-line field; a multiline input shows its first line + `(+N lines)` read-only and
      clicking it opens ✎. The expected field edits this part's answer (the other parts' answers are kept).
    - **Tab / Shift+Tab** move only between the text fields (input → expected → next row's input): Tab is
      consumed before egui's focus navigation and the row buttons use `Sense::CLICK` (not focusable).
      **Enter** commits and moves on the same way; Enter in the last row's expected lands on the **ghost row**
      (an empty row at the bottom), and Enter in the ghost row's answer adds the sample and returns to its input
      (`input Tab answer Enter …`). Escape reverts a field (discards the ghost row).
    - Changes are sent as `SetSample` on Enter or focus loss, never per keystroke; the ghost row is added
      (`index: None`, current part only) when focus leaves it. Buffers follow the stored sample when it changes.
      Nothing runs on edit.
    - 🗑 → `RemoveSample` from the current part, no confirmation. A stale run (input edited after it) is dimmed
      with "edited – not re-run" (also in the status line).
    - **✎** expands an editor under the row: multiline input, one checkbox + answer per part (the description's
      parts, at least 2), Save / Remove from part N / Cancel. **+ Add** opens it for a new sample with the
      current part checked. Part checkboxes exist only in this editor.
    - Header: **▶ Run samples**, **+ Add**, **Reset to fetched samples** (`ResetSamples`). The list scrolls
      beyond 60 % of the available height.
  - **Output:**
    - A run selector ("latest (auto)" or any run record of the part), **Run real input**,
      **Submit…** and Cancel.
    - A status line: a spinner, the badge, the duration, the answer and "expected" for a Fail.
    - Below that is the scene (`scene_ui`), then the `timeline_ui` bar with an fps field and a `live` marker.
  - **Log:** a resizable bottom panel with the build log and then stdout, stderr and protocol log lines,
    colored by kind. It is virtualized with `show_rows` and sticks to the bottom.
- **Dialogs** (`egui::Modal`):
  - **Submit:** shows the part and answer. Only **Confirm submit** sends `Command::Submit`.
  - **Scaffold:** template (from `core.templates()`), name, year, day and parts → `Scaffold`.
  - **Login:** `adv_auth::manual_instructions("aoc")`, **Open login page** (`ctx.open_url`), and a
    password-masked token field → `Login { token }`. It opens automatically on `AuthRequired`. It shows a
    spinner while the token is validated and the error if validation fails.
- **Toasts:** bottom-right, for `Notice`, `Error`, submit outcomes, scaffolding and login. They expire after 5 s
  (errors after 10 s) and have a ✕ to dismiss.
- **Setup:** `AdvApp::new` opens `Project::locate(cwd)` (a local `.adv/` project, else the per-user
  configuration). A per-user configuration with no `solution_roots` shows a setup screen instead of
  the workspace: a folder field (default `~/advent`) and **Use this folder**, which creates the
  folder, adds it to the user level (`add_solution_dir`) and starts the engine. **⚙ Configuration…**
  opens the configuration window there too; adding a solution directory in it starts the workspace. If the
  config fails to load, the screen shows the error and a **Retry** button.
  `AdvApp::with_located` takes the lookup result directly (tests).

## Module map
| file | key items |
|---|---|
| [src/main.rs](src/main.rs) | `main` of the `advent` binary (a GUI-subsystem exe in release builds on Windows): `NativeOptions` (title "adv", `persist_window`), starts in the directory given as the first argument, else the current directory, and the creation callback that stores the `egui::Context` in a `OnceLock` read by the waker, starts `AppCore::start` with `kinds` = builtin + custom, restores the theme and checks the credential store once |
| [src/lib.rs](src/lib.rs) | `Action` ([:27](src/lib.rs:27)), `tone_color`, `badge_ui`, `shape_texts` (test helper) |
| [src/app.rs](src/app.rs) | `AdvApp` ([:56](src/app.rs:56)) with `new`, `with_core`, `load_settings`/`save_settings` ([:447](src/app.rs:447)), `year`/`set_year`, `show` ([:530](src/app.rs:530)); `THEME_KEY`, `YEAR_KEY` and the `eframe::App` impl; `CoreStarter`; `AuthStatus`; `egui_registry`/`kind_registry`; the private `Workspace` (`handle_events` [:150](src/app.rs:150), `sync_dock` [:198](src/app.rs:198), `ui` [:223](src/app.rs:223), `apply` [:349](src/app.rs:349); `year`, `fix_year`); `Viewer` (the `TabViewer`) |
| [src/config_window.rs](src/config_window.rs) | `ConfigWindow` (`new`, `refresh`, `ui` → `ConfigOutput { reload, forget, closed }`, `forgotten`), `add_solution_dir`, `file_buttons` |
| [src/leaderboard_window.rs](src/leaderboard_window.rs) | `LeaderboardWindow` (🏆 **Leaderboards** in the top bar; `request(year)` → `ViewLeaderboards` once per year shown, `ui` → `LbOutput { actions, closed }`): follows the list's year (◀ ▶ send `SelectSet`), **⟳ Refresh** (`RefreshLeaderboards`; its tooltip says how old the data is and when AoC's 15-minute limit allows the next fetch), board selector `Flock · #2/12`, `you: #2 of 12`, a link to the board's page, the standings grid with your row highlighted and scrolled into view, and a join-code field (`JoinLeaderboard`); pure `board_label`, `refresh_hint` |
| [src/os.rs](src/os.rs) | `Platform`, `Launch`, pure `open_with_commands`/`reveal_commands`/`terminal_commands`/`open_with_label`, `run_first`, `open_default`/`open_with`/`reveal`/`open_terminal` |
| [src/list.rs](src/list.rs) | pure `year_entries(tree, now)`/`neighbours` → `YearEntry` (`short`/`long`, `loading`, `failed`, `refresh_hint`), `total_stars_text`, `relative_time`; `year_picker_ui` → `Vec<Action>` (`SelectSet`, `Send(RefreshSet)`); pure `list_view` → `RowView` (`stars: StarsView::{Glyphs, Unknown, Loading}`, `unread`) + `RowBody::{None, Single, Many}`, `stars_view`, `stars_text`; `list_ui` |
| [src/tab.rs](src/tab.rs) | `TabState` (`list_part`), `tab_ui`, `samples_ui` (maps row/editor events to commands), `output_ui`, `log_ui`, `tab_title` |
| [src/sample_rows.rs](src/sample_rows.rs) | pure `FieldBuf`/`RowBuf`/`RowsState::sync`, `row_commit`, `ghost_sample`, `tab_order`/`step`/`enter_target`, `single_line`/`preview`, `SampleEditor` (`new`, `from_sample`, `sample`, `modified`, `follow`), `editor_parts`; `rows_ui` → `Vec<RowEvent>`, `editor_ui` → `EditorEvent` |
| [src/doc.rs](src/doc.rs) | `segments` (pure grouping of inlines), `doc_ui` ([:99](src/doc.rs:99)), `em_color` |
| [src/modals.rs](src/modals.rs) | `SubmitDialog`, `ScaffoldDialog` (IDE-style: template, name, location + **Browse…** (`rfd`), folder name that follows the name until edited, year/day/parts; starts from `AppCore::new_solution_defaults`; `request()` validation sends `dest = location/folder`), `LoginDialog`, `DialogResult` |
| [src/toasts.rs](src/toasts.rs) | `Toasts` (`push`, `prune` → time until the next expiry, `ui`) |
| [src/logic.rs](src/logic.rs) | pure logic: `verdict_badge`/`run_badge`, `submit_state` ([:120](src/logic.rs:120)), `choose_run` ([:176](src/logic.rs:176)), `Playback` ([:219](src/logic.rs:219)), `sync_tabs`, `selectable_parts`, `log_row`, `submit_outcome_text`, `format_duration` |
| [tests/smoke.rs](tests/smoke.rs), [tests/bin/fake.rs](tests/bin/fake.rs) | the headless smoke test and its helper solution binary (`adv-gui-fake-solution`) |

## Data flow & concurrency model
- **Threads.** The UI thread never blocks. `AppCore` runs its own runtime thread, and its waker calls
  `egui::Context::request_repaint`, so the UI redraws whenever events arrive. Commands are
  fire-and-forget (`core.send`).
- **Per frame** (`Workspace::ui`):
  1. `drain_events`: `TreeChanged` re-clones the tree (it is not cloned every frame); auth, toast and dialog events are handled.
  2. Top bar, then the list panel. The rows are rebuilt each frame from the cached tree (cheap), so
     they follow the open tabs' parts.
  3. `sync_dock`: the dock tabs are diffed against `open_sessions()`. Tabs the user just closed are kept out
     (`closing`) until the engine has applied `Close`, so they don't flicker back.
  4. `DockArea::show_inside` → `tab_ui` for each visible tab.
  5. Dialogs.
  6. The collected `Action`s are applied: send, focus, change the year (`SelectSet` → `select_set`), or open a dialog.
- **Reading sessions.** `tab_ui` takes a small `Snap` (title, selection, the current part's samples and
  run summaries) under one `with_session`. The description and the log are drawn *inside*
  `with_session`, so nothing large is cloned; the log draws only its visible rows. The scene is drawn inside `with_scene(part, key,
  frame)`, using the engine's per-run cache of the reconstructed frame. A frame that was thinned away falls back to the live scene.
- **EguiCtx** is kept per tab, keyed by view id, with salt `"<event>/<set>/<day>/<view>"`. It holds zoom and pan,
  and the salt keeps egui ids unique across tabs.
- **Timeline/playback** (`logic::Playback`):
  - `follow` shows the live scene while a run is going, and stays on it afterwards.
  - Scrubbing or stepping turns `follow` off; going back to the last frame turns it on again.
  - A new run (a different key or `started_at`) resets to following.
  - Play advances `current` at the chosen fps from `stable_dt` and calls `request_repaint_after`.
  - `timeline_ui`'s own one-step-per-call auto-advance is undone right after the call.
- **Run selection** (`logic::choose_run`): in auto mode the output area shows the most recently started run, preferring the selected
  solution. For a finished sample batch it shows the first sample, unless one is still running. Picking a run
  in the combo pins it until it disappears. Run samples / Run real input switch back to auto mode.
- **Submit enablement** (`logic::submit_state`): this uses the latest *real* run of the selected solution. Submit is disabled
  while that run is running, has no answer, is Pass (already accepted), is KnownWrong, is Fail (it differs from the accepted
  answer), or the part is already solved. The tooltip shows the reason.
- **Persistence:** eframe `persistence` stores the window geometry (`persist_window`), `adv.theme` and `adv.year` (`AdvApp::load_settings`/`save_settings`).
  Open tabs are restored by the engine (`state.open_tabs`), not by the GUI.

## Extension points
- **Adding a panel to the puzzle tab:**
  1. Add any per-tab state you need to `TabState`.
  2. In `tab_ui` ([src/tab.rs](src/tab.rs)), add an `egui::Panel::{left,right,bottom}((salt, id.set, id.puzzle))`
     **before** the `CentralPanel`. Panels must be shown before the central panel in egui 0.37's
     `Ui`-based panel API.
  3. Read data inside `core.with_session(&tab.id, |s| …)` and keep the closure short.
  4. Return what the user did as `Action`s through `cx.actions`, and never call `core.send` from drawing code.
  5. Add a toggle next to Description/Log in the header if the panel should be optional.
- **A new top-level dialog:** add an `Option<YourDialog>` to `Workspace`, an `Action` variant to open it,
  and handle its `DialogResult` in the dialogs block of `Workspace::ui`.
- **Custom view kinds** need nothing here. Register them in `adv-viz-custom` (`register_kinds` and
  `register_egui`), which `kind_registry()` and `egui_registry()` call.
- **Decision logic** belongs in `logic.rs`, as a pure function with a unit test.

## Testing
`cargo test -p adv-gui` (about 1 s after the build) and `cargo clippy -p adv-gui --all-targets` (clean).
- **Unit tests (45):**
  - badges and durations
  - submit enablement for every verdict, running, no answer and solved
  - submit outcome texts
  - run choice (auto, sample batch, pinned, vanished)
  - playback (follow, scrub, resume, new run, fps accumulation, end stop)
  - `sync_tabs`, `selectable_parts`, `log_row`
  - the list (`list.rs`): year entries and ◀/▶ neighbours; only the chosen year's days are drawn;
    a row shows part 2 after part 1 is solved and follows a tab override; one solution inline vs. several listed;
    stars and locked rows
  - progress status (`list.rs`): unknown `?` vs known `☆☆`; a spinner only for unknown stars while `Loading`, with cached stars kept;
    `?★`, ` · …` and ` · ⚠` (and the failure message) in the year entries; "updated 3 h ago" / "never updated"; `relative_time`;
    unread rows (`Day N` without the stale title, one `new` pill painted); ⟳ vs spinner vs ⚠ painted in the picker; a simulated
    click on the painted ⟳ (pointer move, press and release through `run_ui`) yields exactly `Send(RefreshSet(2024))`
  - doc segment grouping, plus a headless doc render
  - scaffold dialog defaults and validation, the submit and login commands
  - toast expiry, cap and dismiss
  - the samples list (`sample_rows.rs`): buffers following the stored sample, row commits keeping other parts,
    ghost samples, Tab order skipping multiline inputs, editor parts / save / follow; headless `run_ui` with key
    events: Tab and Shift+Tab move between fields only, a non-focusable button takes no Tab stop, Enter commits and
    moves on (last row → ghost row), Tab commits the field it leaves, Escape reverts, ghost-row quick entry, stale
    runs show "edited – not re-run"
  - the setup form adding a folder to the user level
  - `os.rs` command builders for Windows, macOS and Unix (quoting, raw args, fallbacks, `$TERMINAL`, file URIs)
- **`tests/smoke.rs` (5):** a real `AppCore::start_with_services` over a temp project, with a fake provider,
  an in-memory credential store and the `adv-gui-fake-solution` process. It draws frames with
  `Context::run_ui` + `RawInput` (1400×900) and asserts on painted text shapes:
  - the list (year `2025 · 0★`, `Day 1`, `part 1`, the inline solution, `no solution`, no 2024 days) and the "No puzzle open" screen
  - opening day 1 → description, `Samples (1)`, **PASS**, the scene (`Accumulator`, `acc=6`), the list
    solution, the log (stdout and stderr), and a real run's answer in the output area
  - the submit modal ("Submit answer?" / "Confirm submit")
  - `AuthRequired` → the login modal opens by itself
  - the no-project screen, and the configuration window opened from it (nothing written)
  - the configuration window (levels, values with origins, file buttons) over a project with temp user/system
    levels; `AddSolutions` of an empty folder → the "No solutions in this folder" dialog → **Add as solution
    directory** writes the local file and the engine reloads it; **New solution here…** prefills the scaffold
    dialog (the empty folder becomes the solution folder)
  - the year picker: a persisted `adv.year` is restored (only 2024's days drawn), `set_year` switches
    and `save_settings` writes it back, and an unknown persisted year falls back to the default

  No window is opened and nothing touches the network.

## Known limitations / TODO
- The spinner, the `new` pill and the ⚠ were checked headlessly only; their look depends on 6a driving real `Loading`/`Failed` states.
- The stars column has no fixed width, so `?`, a spinner, `★☆` and `🔒` differ slightly in width. Part chips can be off by a few pixels on those rows (as before with `🔒`).
- Not verified interactively. Everything was checked headlessly only: dragging and splitting dock tabs, modal focus,
  toast clicks, and how the ★/☆/🔒/✔/⟳/☀/🌙 glyphs look in the default fonts.
- The dock layout is not persisted. Tabs come back from the engine's `open_tabs` in one leaf.
- The auth status at startup only says whether a token is stored; the token is not validated until the engine uses it.
- The login service id is hardcoded to `aoc` (the only provider).
- An open ✎ editor with unsaved changes keeps them if its sample changes underneath (an unchanged one reloads).
- Row buffers are keyed by merged index: a field that has focus while a removal shifts the rows keeps its text.
- The list highlights the selected solution only for open puzzles. Picking a solution for a puzzle that isn't open opens it.
- Long titles are clipped by the panel width (resize it); rows don't wrap.
- `default_set` is called without `today`, so a new year in December is not preferred over the persisted one.

## Fonts
egui's bundled fonts lack many symbols the UI uses (★ ☆ ✔ …). At startup, `install_symbol_fallback`
([src/main.rs](src/main.rs)) appends the first system symbol font it finds as the last fallback of both families:
- Windows: Segoe UI Symbol / Emoji
- macOS: Apple Symbols
- Linux: DejaVu Sans / Noto Sans Symbols 2

If none is found, those glyphs render as boxes, but nothing breaks.
