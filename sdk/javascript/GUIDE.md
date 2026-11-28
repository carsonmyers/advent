# sdk/javascript — guide
**Language version:** Node 25.9 (`mise.javascript.toml`, `core:node`). Works on Node ≥ 23.6,
the first release that strips TypeScript types by default.

**Purpose / where it fits:** JavaScript is a *guest* of the TypeScript SDK. It has no SDK code of
its own. A JavaScript solution is a plain ES module (`main.js`) that imports
[`sdk/typescript/adv.ts`](../typescript/adv.ts) (and, if wanted, [`kit.ts`](../typescript/kit.ts))
by relative path. Node strips the types from those `.ts` files when it loads them, so the
TypeScript SDK runs unchanged under plain JS, with no build step, no transpiler and no
dependencies. The full host API is documented in [`sdk/typescript/GUIDE.md`](../typescript/GUIDE.md):
everything there applies here, minus the type annotations.

## How the wiring works
- `templates/javascript/main.js.tmpl` imports `"{{sdk_rel}}/sdk/typescript/adv.ts"`. `{{sdk_rel}}`
  is the relative path from the solution to the repo root, so it works at any depth and when the
  solution is run by hand (`node main.js --part 1 < input.txt`), with no env vars needed.
- `templates/javascript/package.json.tmpl` sets `"type": "module"`, so `main.js` is ESM.
  `sdk/typescript/package.json` and `lib/javascript/package.json` do the same for their files.
- The user library is [`lib/javascript/user.js`](../../lib/javascript/user.js), imported as
  `"{{sdk_rel}}/lib/javascript/user.js"` (commented out in the template).
- `jsconfig.json` (editor only) sets `allowImportingTsExtensions`, so TS-server editors resolve
  the `.ts` imports and give completions. The template's parts carry JSDoc
  `@param {import(".../adv.ts").Input}` annotations for the same reason. Node ignores both.
- There is no wrapper module: a re-export file would add a layer without adding anything, and
  importing the host directly keeps one source of truth.

## Module map
| file | contents |
|---|---|
| [`lang.toml`](lang.toml) | harness metadata (`host = "typescript"`, `tier = 2`, `t2 = "full"`, `main = "main.js"`) |
| [`probe/main.js.tmpl`](probe/main.js.tmpl) | the protocol probe ([`sdk/spec/PROBE.md`](../spec/PROBE.md)), tier 1 and 2 steps |
| `../typescript/adv.ts` | `run`, `todo`, `Ctx` (with the view constructors), `Input`, `layout`, view handles (host) |
| `../typescript/kit.ts` | the kit (host) |
| [`../../templates/javascript/`](../../templates/javascript) | `adv.toml`, `main.js`, `package.json`, `jsconfig.json` |
| [`../../lib/javascript/`](../../lib/javascript) | the user's own helpers (`sum`) |

## Usage
```js
import { run, todo } from "../../../../sdk/typescript/adv.ts";
import { bfs } from "../../../../sdk/typescript/kit.ts";

function part1(input, ctx) {
  const lines = input.lines();
  ctx.log(`${lines.length} lines`);
  ctx.value("lines", lines.length);
  return lines.length;
}

run(part1, null);          // or return todo() from an unsolved part
```
The companion runs `node main.js --event aoc --year 2025 --day 3 --part 1 --verbosity 2 --format ndjson --input sample`.

## Views (tier 2, `t2 = "full"`)
The host's view API works from JavaScript unchanged; there is no facade. Everything in the
TypeScript guide's view sections applies: every view kind and op, the builders, lazy declaration,
patch coalescing, the 50 ms flush, the progress throttle, and the per-kind shadows (verbosity 2
sends one snapshot per frame; verbosity 3 sends every patch). View constructors hang off `ctx`,
and `layout` is a named export of `adv.ts`.
```js
import { run, layout } from "../../../../sdk/typescript/adv.ts";

function part1(input, ctx) {
  const g = ctx.grid("map", input.lines(), { title: "Map", palette: { "#": "#666666" } });
  g.set(1, 0, "@");                       // (x, y, value)
  const regs = ctx.map("regs", {}, { sorted: true });
  regs.set("a", 1);
  ctx.layout(layout.row("map", "regs"));
  ctx.frame("step 1");                    // or ctx.frame(() => label), built only when frames are on
  return 0;
}
```
- Options are plain objects (`{ title, palette, ... }`, the host's `ViewOptions`); there are no
  type annotations to drop beyond that.
- Below verbosity 2 the constructors return inert handles, so view calls cost one null check.
  Guard expensive label or data construction with `ctx.viz` (a boolean).
- Kit structures visualize themselves: `input.grid().show(ctx, "map")` makes later `g.set(p, v)`
  calls patch the view, and `bfs`/`dijkstra`/`astar`/`floodFill` take `{ viz: [ctx, "map"] }`.

## Testing
- `MISE_ENV=javascript mise exec -- cargo xtask lang-check javascript` scaffolds the template at
  `solutions/lang-dev/javascript/a/b/probe`, runs the probe through adv's runner, and checks the
  template stub. The host's own tests (`node --test "sdk/typescript/tests/*.test.ts"`,
  `cargo xtask sdk-test typescript`) cover the protocol and kit.

## Known limitations
- `hello` reports `"sdk": "typescript/0.1"`, because the host's `run` has no option to set the SDK
  name. Nothing checks it, but adv can't tell JS solutions apart from TS ones by it.
- Everything in the host's limitations applies (Node's default stack depth, `number` precision,
  `keyOf` for plain objects).
- Error locations point at `main.js` lines as usual; there's no source mapping to worry about
  because the user's code isn't transformed.
- Node ≥ 23.6 is required even though the solution itself is plain JS, because the SDK is `.ts`.
