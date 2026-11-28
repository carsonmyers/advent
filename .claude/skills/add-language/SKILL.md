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

## 1. Preflight
- `git status --short` must be clean and the branch must be `main`. If it isn't, stop and ask the user
  to commit (worktrees branch from HEAD, so uncommitted work would be invisible to the agents).
- mise: `mise --version`. If it's not on PATH, use
  `$LOCALAPPDATA/Microsoft/WinGet/Packages/jdx.mise_Microsoft.Winget.Source_8wekyb3d8bbwe/mise/bin/mise.exe`.

## 2. Show the list
Run `cargo xtask langs`. It prints every language below T3 in priority order with columns `#`,
`language`, `status` (none / T1 / T2 / T2-lite), `next` phase, `host`, `version`, `mise` (profile
exists) and the note. Show it to the user as a compact table, adding each language's **effort**
(T1 / T2 / T3) and **pop** from its row in the CATALOG.md tables. Point out partly done
languages ("ruby: T1 done, next B").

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

Wait for the completion notifications. Don't poll. If an agent fails or stops short, read its
report. Relaunch it with a corrected prompt at most once. Otherwise leave that language at its
current tier and report why.

## 5. Merge each finished phase
For each agent (in the order they finish):
1. `git diff --stat main...<branch>`: **only the owned paths** of that phase may change (see
   the brief's rules). Revert or drop anything else, and note it.
2. Read the diff of `lang.toml`, `GUIDE.md`, the template, and at least skim the SDK. Check:
   stdlib only, the version is pinned, no network at solve time, no absolute paths in the
   templates.
3. `git merge --no-ff <branch> -m "lang/<id>-<phase>: merge"`.
4. Verify on main: `MISE_ENV=<id> mise exec -- cargo xtask lang-check <id>`, plus
   `cargo xtask sdk-test <id>` after phase C, plus `cargo test -q -p xtask`. If something fails,
   fix it yourself if it's small; otherwise relaunch the phase once with the failure output.
5. Integration edits (the agents must not make these), in one follow-up commit
   `lang/<id>: integrate phase <X>`:
   - `docs/languages/CATALOG.md`: append the agent's corrections to "Corrections log", fix the
     language's row (mise backend ✓, effort, notes). **Never edit the Priority list.** It belongs
     to the user.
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

## 6. Report and stop
Report per language: the tier reached, the toolchain version, the real versus estimated effort,
notable gotchas, open requests, and anything left undone. Then run `cargo xtask langs` once more
and show the top of the list, so the user sees what's next. **Stop.** Don't start more
languages.
