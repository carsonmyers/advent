/**
 * Your personal shared utility library for TypeScript solutions.
 *
 * It lives at lib/typescript in the adv project. Every solution scaffolded from the TypeScript
 * template can import it by relative path (the template has the import commented out):
 *
 * ```ts
 * import * as user from "../../../../lib/typescript/user.ts";
 * const total = user.sum(input.ints());
 * ```
 *
 * Put helpers here that you find yourself copying between days. If a helper would be useful to
 * every adv user, consider proposing it for the kit instead (sdk/spec/KIT.md, spec-first).
 * Node runs this file directly, so stick to erasable TypeScript (no enums, namespaces or
 * parameter properties), use `import type` for types and include `.ts` in relative imports.
 */

/** Add up numbers (0 for none). An example helper: replace or extend it freely. */
export function sum(xs: Iterable<number>): number {
  let s = 0;
  for (const x of xs) s += x;
  return s;
}
