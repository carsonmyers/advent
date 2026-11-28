# lang/erlang — phase A (core → T1)

## 2026-11-28 · lang/erlang-A

### What was built
- `mise.erlang.toml`: `erlang = "29.1.3"` (core:erlang, precompiled aarch64-apple-darwin tarball).
- `sdk/erlang/src/adv.erl` (public API), `adv_invocation.erl` (flags/env), `adv_emit.erl`
  (JSON via OTP 27+ `json`, gating, writing). API: `adv:run(Args, P1[, P2[, Opts]])`,
  `run_with/5`, `log/2,3` + `trace/debug/info/warn/error`, `value/3`, `progress/2,3,4`,
  `send/2`, `verbosity/part/is_sample/invocation`, `lines/1`, `not_implemented/0,1`.
  `Opts = #{sdk => <<"elixir/0.1.0">>}` is the guest hook for the `hello` name.
- `sdk/erlang/build.escript`: incremental (mtime + OTP-release stamp), atomic (temp + rename)
  compile of `sdk/erlang/src` and `lib/erlang` into `<root>/.adv/erlang/lib/{adv,user}/ebin`.
- `templates/erlang/{adv.toml.tmpl,main.erl.tmpl}`: `[build] escript {{sdk_rel}}/sdk/erlang/build.escript`
  with `lock = "erlang"`; `[run] escript main.erl`; main.erl's `%%! -pa` line (line 2) puts both
  ebin dirs on the code path, relative to the solution dir.
- `lib/erlang/user_lib.erl` (`chunks/2`; module named `user_lib` because `user` is an OTP module).
- `sdk/erlang/probe/main.erl.tmpl`, `sdk/erlang/lang.toml` (tier 1), `sdk/erlang/GUIDE.md`.

### Beam cache layout (for the elixir/gleam guests)
```
<root>/.adv/erlang/lib/OTP_RELEASE
<root>/.adv/erlang/lib/adv/ebin/{adv,adv_invocation,adv_emit}.beam
<root>/.adv/erlang/lib/user/ebin/<lib/erlang modules>.beam
```
Load with `-pa <root>/.adv/erlang/lib/adv/ebin` or `ERL_LIBS=<root>/.adv/erlang/lib`; build with
`escript <root>/sdk/erlang/build.escript` under `lock = "erlang"`. All SDK modules are `adv`/`adv_*`.

### Commands run
- `mise --version` → 2026.11.14 macos-arm64; `mise registry erlang` → `core:erlang`.
- `mise trust --all && MISE_ENV=erlang mise install` → erlang@29.1.3 in 5.3 s (precompiled).
- escript header experiment: line 1 may be a plain `%%` comment (no shebang needed), line 2
  `%%! -pa dir` works; `-module(main).` is allowed; nonexistent `-pa` dirs are dropped silently.
- First build: OTP 29 warns `'catch ...' is deprecated` → replaced with `try`.
- First manual run failed (`undefined function adv:run/3`): wrong `sdk_rel` depth in my scratch
  copy, not an SDK bug.
- Manual checks (ndjson, `--part=2`, FAIL → exit 1, `ADV_PART` env, part 3 → exit 2,
  `--part x` → exit 2, unknown flag, plain mode logs to stderr): all as expected.
- 3 MB / 200 000-line input: part 1 in 0.5 s wall.
- `MISE_ENV=erlang mise exec -- cargo xtask lang-check erlang` →
  `13 passed, 0 failed, 3 skipped (above tier 1)` (run twice, the second from an empty cache).
- Manual run from `solutions/lang-dev/erlang/a/b/probe`: build command, then
  `escript main.erl --part 1 < input.txt` → `3`; part 2 → the escape string. Template stub:
  part 1 → `3`, part 2 → exit 3 "part 2 is not implemented yet".
- `mise install erlang@27.3.4.20` (user-level mise install, not system-wide), then build + probe
  under OTP 27 → works (so `min_version = "27.0"`).
- build.escript checks: syntax error in a lib file → reported with file:line:col, exit 1; a
  deleted lib module's beam is pruned; an unchanged tree rebuilds nothing.

### Catalog corrections
- Effort: T1 was **S–M** (catalog: M). Precompiled OTP via mise made the toolchain trivial.
- mise backend `core:erlang` verified on macOS arm64 (precompiled, no kerl build).
- Gotcha: escript only reads `%%!` emulator flags from line 2 (or 3 with a shebang/encoding line).
- Gotcha: `-pa` drops nonexistent dirs, so a run before the first build gives `undef adv:run/3`.
- Gotcha: `user` is an OTP module; the user library module is `user_lib`.
- Gotcha: `<<"é">>` truncates code points; non-ASCII binary literals need `/utf8`.
- Gotcha: set stdio to `{encoding, latin1}` + binary and write pre-encoded UTF-8; otherwise output
  depends on the locale / gets double-encoded.
- No big-stack thread needed: BEAM process stacks grow on the heap.

### Requests for integration
- None required. Optional: `.adv/` is already gitignored, so the beam cache needs no `.gitignore`
  line. Windows was not verified on this machine (macOS); `escript.exe` ships with the Windows
  OTP installer, but mise's core:erlang on Windows should be checked by whoever runs Windows.

### Known limitations
- Tier 1 only (no views/kit). Output unbuffered (one write per message).
- Not verified on Windows (this run was on macOS arm64).
