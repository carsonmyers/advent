/// Your personal shared utility library for F# solutions.
///
/// It lives at lib/fsharp in the adv project (project User.fsproj, namespace `User`). Every
/// solution scaffolded from the F# template already references it from its solution.fsproj, so
/// any public helper you add here can be used from every solution:
///
/// ```fsharp
/// open User
/// ...
/// let total = Helpers.sum numbers
/// ```
///
/// Put helpers here that you find yourself copying between days. If a helper would be useful to
/// every adv user, consider proposing it for the kit instead (sdk/spec/KIT.md, spec-first).
/// Keep it free of NuGet packages so solutions build offline.
module User.Helpers

/// Adds up `xs` (zero when empty), for any numeric type. An example helper: replace or extend it freely.
let inline sum xs = Seq.sum xs
