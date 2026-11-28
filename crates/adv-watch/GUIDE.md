# adv-watch — guide
**Purpose / where it fits:** debounced file watching over the solution roots. Raw notify events
become two kinds of solution-level news: `SolutionsChanged(ids)` ("re-run the sample for these")
and `ManifestsChanged` ("re-run discovery, then call `set_registry`"). `adv-app` (WP 2b) and
`adv check --watch` (WP 2a) consume it. It depends only on `adv-core`'s types (`Registry`,
`SolutionRef`, `Manifest`, `WatchSpec`) and never calls `adv-core` functions.

## Module map
| file | key items |
|---|---|
| [src/lib.rs](src/lib.rs) | `WatchEvent`, `WatchConfig`, `WatchError` (contract); `Watcher::start` ([lib.rs:117](src/lib.rs#L117)), `Watcher::set_registry` ([lib.rs:175](src/lib.rs#L175)), `Drop`; notify plumbing: `flatten` ([lib.rs:195](src/lib.rs#L195)), `handle_batch` ([lib.rs:225](src/lib.rs#L225)), `pending_roots_loop` ([lib.rs:318](src/lib.rs#L318)) |
| [src/filter.rs](src/filter.rs) | pure mapping: `PathFilter` ([filter.rs:47](src/filter.rs#L47)) with `new`, `classify` ([filter.rs:119](src/filter.rs#L119)), `owner_of`, `errors`, (crate) `skip_dir`; `ChangeKind`, `Hit`, `ALWAYS_IGNORED_DIRS`, `is_editor_temp` |
| [src/cache.rs](src/cache.rs) | (private) `ContentCache` (`seed`, `observe`, `forget_tree`), `hash_file`, `MAX_HASH_BYTES` (1 MiB) |
| [src/path.rs](src/path.rs) | (private) `NormPath` (per-component comparison keys), `strip_verbatim`, `canonicalize_lenient` ([path.rs:101](src/path.rs#L101)), `nearest_existing_ancestor` |
| [tests/watch.rs](tests/watch.rs) | real-filesystem integration tests |

## Data flow & concurrency model
```
notify (OS thread) ─▶ notify-debouncer-full (its own thread, window = config.debounce, min 10 ms)
   └─▶ handle_batch  [debouncer thread]
         flatten: notify kinds → (path, Created|Modified|Removed); renames split into
                  Removed(old) + Created(new); Access and Modify(Metadata) ignored;
                  rescan flag → ManifestsChanged
         .gitignore touched? → rebuild PathFilter first
         Removed but a file again (replace-by-rename) → treated as Modified
         Modified directory → dropped (no content; children report themselves)
         PathFilter::classify(path, kind, is_dir) → Hit::Manifests | Hit::Solution(id) | None
         content check (outside the state lock, in event order):
           Removed → ContentCache::forget_tree(path), hit counts
           created dir → hit counts
           created/modified file → hash it; counts only if the hash differs from the cache
                                   (or is unknown: > 1 MiB, unreadable, not cached yet)
         collect into BTreeSet → send ManifestsChanged (if any), then SolutionsChanged(sorted ids)
         on tokio UnboundedSender (never blocks)
```
* **State.** `Arc<Shared>` holds the canonical roots, the `tx`, and `RwLock<State { registry,
  filter }>`. The handler takes a read lock; `set_registry` builds the new `PathFilter` (glob
  compile and `.gitignore` reads) *outside* the lock and swaps it in under a short write lock.
* **Content-hash cache (why focus changes don't re-run samples).** Editors save or touch files
  when the window loses/gains focus (VS Code `files.autoSave: onFocusChange`, JetBrains
  save-on-deactivate), and on Windows notify reports every attribute/timestamp change as a plain
  modify. So `Shared.cache` (`Mutex<ContentCache>`, keyed by normalized path) holds a 64-bit
  hash (std `DefaultHasher`, fixed keys: in-process only) of every watched file — anything
  `classify` maps to a hit, `adv.toml` included. `start` and `set_registry` seed it synchronously
  by walking each solution dir (always-ignored and `.gitignore`d dirs pruned, nested solutions
  walked once, symlinks not followed, at most 20 000 files, files > 1 MiB left out). A created
  or modified file counts only if its hash differs from the cached one; files that are too big,
  unreadable (e.g. locked mid-save) or not cached count conservatively. Files are read outside
  every lock. Identical rewrites, atomic saves of unchanged content, `touch` and permission
  toggles therefore produce nothing; a delete always counts (and forgets the subtree), so a
  delete + recreate with the same bytes fires twice.
* **classify rules** (see the doc comment at [filter.rs:119](src/filter.rs#L119)): outside
  roots / always-ignored dir component below the root → none; file named `adv.toml` → manifests;
  create/remove of a solution dir or an ancestor of one → manifests; unowned path → none, except a
  newly created directory (it may have been moved in with manifests inside) → manifests; inside
  the owner: editor temp names, then `watch.include` (empty = all), `watch.exclude`, then the
  solution dir's `.gitignore`, all matched against the `/`-separated path relative to the solution
  dir → `Solution(id)`.
* **Globs** use `globset` with `literal_separator(true)`: `*` does not cross `/`, so write
  `**/*.py`, not `*.py`, to match at any depth.
* **Owner** = deepest solution dir that is a strict ancestor. Solutions are pre-sorted deepest
  first, so the first match wins.
* **Windows paths.** Roots and solution dirs are absolutized and canonicalized leniently: the
  nearest existing ancestor is canonicalized and the missing tail re-appended. This resolves 8.3
  short names, and on macOS `/var` → `/private/var`. `\\?\` prefixes are stripped everywhere.
  Comparison is per component, lowercased on Windows. Event paths are not canonicalized (they are
  already in the watched root's form, and deleted paths cannot be).
* **Editors that save via temp + rename.** The temp file's events are dropped (`*~`, `.#*`,
  `*.swp/.swo/.swx`, `*.tmp`, `*.crswap`, JetBrains `___jb_tmp___`/`___jb_old___`, vim's `4913`).
  The rename onto the real name arrives as `Created(real)` and fires normally.
* **Roots that don't exist yet.** These are not an error. The nearest existing ancestor is watched
  **non-recursively** (a recursive watch on, say, the drive root would be far too expensive).
  Structural events poke the `adv-watch-roots` helper thread, which runs only if some root was
  missing. Because it is a separate thread, the notify thread never touches the debouncer. The
  helper moves the ancestor watch down as directories appear. Once the root exists, it watches the
  root recursively, unwatches the ancestor and sends `ManifestsChanged` (contents created together
  with the root may have been missed, so the consumer re-discovers). Failing to watch an
  **existing** root makes `start` return `Err`.
* **Drop** takes the debouncer out and calls `Debouncer::stop`, which joins its thread. No events
  arrive after `drop` returns, and since every `Shared` clone is gone, the receiver sees `None`.
* Errors from notify, invalid globs and bad `.gitignore` files are sent as `WatchEvent::Error`
  and never stop the watcher.

## Extension points
* Always-ignored dirs: `ALWAYS_IGNORED_DIRS` in [src/filter.rs](src/filter.rs).
* Editor temp patterns: `is_editor_temp` in [src/filter.rs](src/filter.rs).
* `PathFilter` is public, so front ends can reuse the exact mapping. For example, a "which
  solution owns this file" lookup without a watcher: `PathFilter::new(&roots, &reg).owner_of(p)`.

## Testing
`cargo test -p adv-watch` and `cargo clippy -p adv-watch --all-targets`.
* Unit (`src/filter.rs`, `src/path.rs`): nested solutions, include/exclude globs, empty include,
  ignored dirs and temp files, manifest rules (new dir, removed solution dir, dir modify ignored),
  `.gitignore` (with negation and dir patterns, using a tempdir), invalid globs, Windows
  verbatim/case, lenient canonicalization.
* Integration (`tests/watch.rs`, real tempdirs, 5 s waits): modify/create/rename/delete and an
  atomic temp+rename save; ignored paths (target/, .gitignore, watch.exclude, unowned) produce no
  `SolutionsChanged`; new `adv.toml` in a new dir and edits to an existing one produce
  `ManifestsChanged`; one batch across two solutions gives sorted, unique ids; `set_registry` takes
  effect; a root created after start is picked up; drop closes the channel; identical rewrites
  (in place, via temp + rename, and of `adv.toml`) and metadata-only changes (mtime, readonly
  toggle) produce nothing while real edits, new files, deletes and recreates do; `set_registry`
  seeds the cache.
* Unit (`src/cache.rs`): observe/forget semantics, big files and dirs aren't hashed, seeding
  honors the filter (ignored dirs, `.gitignore`, `watch.exclude`).
* Registries are built by hand (no `Registry::discover`), with `Manifest` literals.

## Known limitations / TODO
* Only the solution dir's own `.gitignore` is honored, not nested `.gitignore` files in subdirs,
  ancestor `.gitignore`s, or `.git/info/exclude`. It is rebuilt whenever any `.gitignore` under the
  roots changes.
* A directory removed *inside* a solution is classified as a file path (include globs like
  `**/*.py` won't match it). Its files usually produce their own events.
* A directory moved into an *existing solution* that itself contains a nested `adv.toml` is
  reported as a source change of the outer solution, not `ManifestsChanged`.
* If a root is deleted after watching starts, it is not re-armed when it comes back (OS-specific
  behavior; notify may report an error).
* `ManifestsChanged` is deliberately over-reported (every new directory outside solutions, rescans).
  Discovery is cheap, and missing a solution would be worse.
* Files over 1 MiB are not deduplicated by content: every modify of them counts. Files beyond the
  20 000-file seeding budget (or un-ignored by a `.gitignore` edit) count on their first event and
  are cached from then on.
* Glob and gitignore matching is case-sensitive even on Windows. Only the path→solution mapping
  is case-insensitive.
