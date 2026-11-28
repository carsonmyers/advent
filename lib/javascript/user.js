/**
 * Your personal shared utility library for JavaScript solutions.
 *
 * It lives at lib/javascript in the adv project. Every solution scaffolded from the JavaScript
 * template can import it by relative path (the template has the import commented out):
 *
 * ```js
 * import * as user from "../../../../lib/javascript/user.js";
 * const total = user.sum(input.ints());
 * ```
 *
 * Put helpers here that you find yourself copying between days. If a helper would be useful to
 * every adv user, consider proposing it for the kit instead (sdk/spec/KIT.md, spec-first).
 * This is an ES module (see package.json): use `export`, and include `.js` in relative imports.
 */

/**
 * Add up numbers (0 for none). An example helper: replace or extend it freely.
 * @param {Iterable<number>} xs
 * @returns {number}
 */
export function sum(xs) {
  let s = 0;
  for (const x of xs) s += x;
  return s;
}
