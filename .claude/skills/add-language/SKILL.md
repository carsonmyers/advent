---
name: add-language
description: Show the language priority list (every language below T3, in docs/languages/CATALOG.md order, partly done ones included) and implement up to 3 chosen languages to a chosen tier, using fresh-context agents in git worktrees. Use when the user asks what languages are next, wants to add or extend support for a solution language (template, SDK, views, kit), or runs /add-language.
---

# add-language

Adds solution languages to adv a few at a time. The catalog and priority list are
`docs/languages/CATALOG.md`. Each language's status is `sdk/<id>/lang.toml` `tier`. The agents'
instructions are `docs/languages/AGENT-BRIEF.md`. You (the integrator) choose, launch, merge and
report. The agents do the language work. **Never continue down the list on your own.** One
invocation = one selection.

Arguments: none (show the list and ask), or language selections `id[:T1|T2|T3][:full|lite]`,
e.g. `/add-language ruby lua:T1 cpp:T3:lite`. The default target is T3. The T2 style defaults to
`full` for ●●● languages and `lite` otherwise (catalog "pop" column).

**The priority list** (`## Priority` in CATALOG.md) is an unordered markdown list, one language
per item: `* <id>` optionally followed by ` — <note>` (`→ <host>` in the note marks a guest). Its
order is the user's. Never reorder it, and only add or remove items as steps 1 and 7 say.

## 1. Preflight
- `git status --short` must be clean and the branch must be `main`. If it isn't, stop and ask the user
  to commit (worktrees branch from HEAD, so uncommitted work would be invisible to the agents).
- mise: `mise --version`. If it's not on PATH, use
  `$LOCALAPPDATA/Microsoft/WinGet/Packages/jdx.mise_Microsoft.Winget.Source_8wekyb3d8bbwe/mise/bin/mise.exe`.
- Run `cargo xtask langs`. Below the table it prints up to two lines, which drive the pre-steps:
  - `no catalog entry: <ids>`: priority items with no row in the `## Catalog` tables.
  - `implemented (T3), still in the priority list: <ids>`.
- **Pre-step: implemented languages.** If that line is present, ask (AskUserQuestion, one
  question): "<ids> are at T3 but still in the priority list. Remove them?" with the options
  `Remove all (Recommended)`, `Keep them`. (The user can name a subset via Other.) Remove only
  what the user approves. Never remove anything without asking here.
- **Pre-step: missing catalog entries.** If that line is present, ask: "<ids> have no catalog
  entry, so their agents would get no wiring notes or effort estimate. Create entries now?" with
  `Create all now (Recommended)`, `Only for languages I select this run`, `Skip`. Create the
  approved ones as described in "Writing a catalog entry" below.
- If either pre-step changed CATALOG.md, commit it now (`languages: catalog upkeep (<what>)`), so
  the tree is clean before any worktree is made. Then re-run `cargo xtask langs` for step 2.

### Writing a catalog entry
One table row per language, in the family section that fits (`### .NET`, `### JVM`, …; add a
section if none fits), with the columns from "How to read the catalog": `id`, `language`,
`runtime / host`, `pop`, `mise`, `import wiring`, `JSON`, `effort` (T1 / T2 / T3, `—` where the
host covers it), `notes`.
- **mise**: check the real backend with `mise registry <tool>` (or `mise registry | grep <tool>`),
  and leave the ✓ off: only an agent that has installed the toolchain on Windows adds it.
- **import wiring**: how a solution at any depth reaches `sdk/<id>` and `lib/<id>` (flag, relative
  import, env path, launcher). **JSON**: whether the stdlib can encode it (and parse it, for the
  T3 runner). Estimate effort with the S/M/L/XL rules, and compare with similar rows and the
  Corrections log. Search the web if you're unsure about a toolchain's Windows support or a
  stdlib feature.
- Show the drafted rows to the user in your next message (they will be committed with the
  pre-step commit, or with the language's first phase).

## 2. Show the list
`cargo xtask langs` prints every language below T3 in priority order with columns `#`,
`language`, `status` (none / T1 / T2 / T2-lite), `next` phase, `host`, `version`, `mise` (profile
exists) and the note. Show it to the user as a compact table, adding each language's **effort**
(T1 / T2 / T3) and **pop** from its row in the CATALOG.md tables. Point out partly done
languages ("ruby: T1 done, next B") and any language still without a catalog entry.

With no arguments, ask with AskUserQuestion:
- **Question 1** (multiSelect): "Which languages should this run work on? (max 3)". Offer the first 4
  pending languages as options (label = id, description = status + effort + note). The user can
  type others via "Other" (comma-separated ids).
- **Question 2**: the target tier for the selection (`T3 (Recommended)`, `T2`, `T1`). If the user
  wants different targets per language, they can type `id:T2, id:T3` in Other.

## 3. Validate the selection
- **Hosts.** A guest's host is `lang.toml` `host`, or `→ <host>` in its priority note. The host
  must be at least at the tier each guest phase needs: guest A needs host ≥ T1, guest B needs
  ≥ T2, guest C needs T3. If it isn't, add the host to the run with the needed target, and tell
  the user.
- **Limit: at most 3 languages per run, hosts included.** If there are more, refuse and ask the
  user to trim. Three parallel agents, plus reviewing and merging their work, is what one session
  handles well.
- Drop selections already at or above their target, and say so.
- **Catalog entries.** Every language in the run (hosts included) needs a catalog row before its
  first agent starts, because the row is the agent's NOTES. Write any that are missing now (see
  "Writing a catalog entry"), even if the user chose `Skip` in step 1. Commit them
  (`languages: catalog entries for <ids>`) before launching.
- Phases per language: from its current tier up to the target. tier 0 → A, 1 → B, 2 → C. A, B
  and C run **in sequence** for one language, because the kit's instrumentation (KIT.md §4)
  needs views and both phases touch `lang.toml`/`GUIDE.md`. Different languages run in parallel.
  A host's phase must be merged before its guest's phase of the same tier starts.

Confirm the plan in one line ("ruby A→B→C, cpp A→B→C (lite), lua A") and proceed.

## 4. Run each wave
A wave is the next phase of every language that can start now. Launch one agent per language in
a **single message** (parallel): `Agent` with `isolation: "worktree"`,
`subagent_type: "general-purpose"`, `run_in_background: true`,
`description: "<id> phase <X>"`, and this prompt (fill every value):

```
You are a language agent for the adv repository. First read docs/languages/AGENT-BRIEF.md in
full and follow it exactly. Your assignment, which replaces the {{UPPERCASE}} placeholders in the
brief (lowercase {{placeholders}} in the brief are template syntax; leave them alone):

- ID: <id>
- DISPLAY: <display name>
- PHASE: <A|B|C>
- TIER: <current tier, 0 if none>
- T2: <full|lite>
- HOST: <host id, or empty>
- NOTES: <the catalog row: wiring, JSON, mise backend, effort, notes>

Work only in your worktree. When you are done, commit once as the brief says and return the final
report described in the brief.
```

For phases B and C, add to NOTES what the earlier phases' reports said matters (the SDK layout,
gotchas, the host's state for a guest), and anything a parallel agent is changing that this one
must not depend on.

Wait for the completion notifications. Don't poll. If an agent fails or stops short, read its
report. Relaunch it with a corrected prompt at most once. Otherwise leave that language at its
current tier and report why. If a guest agent requests a change in its host's SDK while the
host's next phase is running, forward it to that agent (SendMessage) rather than editing the
host's paths yourself.

## 5. Merge each finished phase
For each agent (in the order they finish):
1. `git diff --stat main...<branch>`: **only the owned paths** of that phase may change (see
   the brief's rules). Revert or drop anything else, and note it.
2. Read the diff of `lang.toml`, `GUIDE.md`, the template, and at least skim the SDK. Check:
   stdlib only, the version is pinned, no network at solve time, no absolute paths in the
   templates, and a launcher run command (`dotnet run`, `cargo run`, …) ends with `--`.
3. `git merge --no-ff <branch> -m "lang/<id>-<phase>: merge"`.
4. Verify on main: `MISE_ENV=<id> mise exec -- cargo xtask lang-check <id>`, plus
   `cargo xtask sdk-test <id>` after phase C, plus `cargo test -q -p xtask`. When a host changed,
   re-run `lang-check` for its guests too. If something fails, fix it yourself if it's small;
   otherwise relaunch the phase once with the failure output.
5. Integration edits (the agents must not make these), in one follow-up commit
   `lang/<id>: integrate phase <X>`:
   - `docs/languages/CATALOG.md`: append the agent's corrections to "Corrections log", fix the
     language's row (mise backend ✓, effort, notes). Don't touch the Priority list here.
   - `.gitignore` / `SKIP_COPY` in `crates/adv-core/src/scaffold.rs` for build dirs the agent
     requested (run `cargo test -q -p adv-core scaffold` after).
   - `README.md` (the language list in the intro and the requirements line) and the SDK row in
     `ARCHITECTURE.md`.
   - `docs/LOG.md`: one line per merged phase.
   - Any other "Requests for integration" that are small and safe. List the rest for the user.
6. `mise.<id>.toml` stays in the repo. It is already off by default (it only loads when MISE_ENV
   names it), so there's nothing to disable.
7. Remove the worktree and branch once merged (`git worktree remove <path>`,
   `git branch -d <branch>`).

Then start the next wave (step 4) for languages with phases left.

## 6. Report
Report per language: the tier reached, the toolchain version, the real versus estimated effort,
notable gotchas, open requests, and anything left undone.

## 7. Clean up the priority list and stop
Remove from the Priority list every language **this run** brought to T3 (only those: anything
else at T3 is the next run's pre-step question). Languages left at T1/T2 stay where they are.
Commit (`languages: remove <ids> from the priority list (T3)`). Then run `cargo xtask langs` once
more and show the top of the list, so the user sees what's next. **Stop.** Don't start more
languages.
