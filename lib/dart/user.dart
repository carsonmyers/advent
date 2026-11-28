/// user: your personal shared utility library for Dart solutions.
///
/// It lives at lib/dart in the adv project. Every solution scaffolded from the Dart template
/// can import it with a relative path (no pubspec needed), next to the SDK import:
///
/// ```dart
/// import '../../../lib/dart/user.dart';   // the template writes the right number of `../`
/// ...
/// final total = sum(inp.ints());
/// ```
///
/// Put helpers here that you find yourself copying between days. If a helper would be useful to
/// every adv user, consider proposing it for the kit instead (sdk/spec/KIT.md, spec-first).
/// Use only `dart:` libraries, so solutions keep running without a pubspec.
library;

/// Adds up [xs] (0 for an empty iterable). An example helper: replace or extend it freely.
int sum(Iterable<int> xs) => xs.fold(0, (a, b) => a + b);
