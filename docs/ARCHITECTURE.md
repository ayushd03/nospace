# Architecture

nospace is a rule engine with thin front ends. Knowledge about tools lives in data files, cleanup logic lives in one Rust crate, and the CLI and desktop app only call that crate and show the results.

```
rules/*.toml ──▶ Registry ──▶ scan ──▶ Report ──▶ user picks ──▶ clean ──▶ Outcomes
  (data)         (validate)   (read-only)                         (re-check, delete)
```

## Layout

| Path | Role |
|---|---|
| `rules/` | One TOML file per tool. Embedded into the binary at build time. |
| `crates/core/` | The engine. No UI code, no global state. |
| `crates/cli/` | `nospace` command. Argument parsing and printing only. |
| `apps/desktop/src-tauri/` | Tauri shell. Commands that forward to the core, the menu bar item and the background watch. |
| `apps/desktop/src/` | React UI. `lib/api.ts` is the only file that talks to Rust. |

## Core modules

| Module | Responsibility |
|---|---|
| `rule` | The rule file schema (serde types). |
| `registry` | Loads built-in and user rules, validates them. |
| `env` | The machine being scanned: OS, home folder, allowed variables. Passed in explicitly so tests can fake it. |
| `safety` | Pattern validation and the pre-delete path guard. |
| `discover` | Turns a target into concrete paths, per strategy. |
| `size` | Measures allocated blocks without following symlinks or crossing Unix device boundaries. |
| `map` | Measures directories on the home volume and shares hard-link accounting across siblings. Small root lists stream as folders finish. Child listings arrive sorted in one response, not one event per file. |
| `scan` | Runs discovery and sizing in parallel, lets specific rules win over `fallback` ones, drops items nested inside other items, and builds the `Report`. |
| `apps` | Asks Spotlight which apps are installed and when each was last opened. Backs the `unused-apps` and `app-leftovers` strategies. macOS only. |
| `choices` | The user's "Always clean" and "Never clean" lists, applied to a report after every scan. |
| `advice` | Entries for the "Needs you" lane: `report` targets, places that need Full Disk Access, and local Time Machine snapshots when space is low. Never deletes. |
| `clean` | Removes approved paths after re-checking them. |

## Desktop shell

| Module | Responsibility |
|---|---|
| `main` | Commands for the UI, window handling, and `run_scan`, the one place a scan is started and remembered. It keeps the unfiltered report, so changing a choice re-applies it without scanning again. |
| `monitor` | The background watch: reads free space every 30 seconds, decides when to alert, and runs the menu bar's quick clean. |
| `tray` | The menu bar item and its menu. |
| `settings` | Preferences, stored as JSON in the config folder. |
| `history` | Per-rule sizes from an earlier scan, so a scan can say what grew. |

The shell passes `Report::selections(Safety::Safe)` to `clean_bulk` for unattended cleaning. The engine rechecks recency and safety before removing each item.

## Desktop UI

| Path | Role |
|---|---|
| `src/App.tsx` | State and flow. One screen; scanning and cleaning update it in place. |
| `src/lib/api.ts` | The only file that calls Rust. |
| `src/lib/selection.ts` | Selection as a set of item keys; everything else derives from the report. |
| `src/lib/lanes.ts` | The three lanes and their copy. |
| `src/lib/glyphs.ts` | Tool marks by rule id. Rules without one get their category's icon. |
| `src/components/` | One component per file: `Overview` and `StorageBar` (top), `Group`, `Row` and `AdviceRow` (list), `ChoiceMenu`, `Footer`, `ConfirmDialog`, `SettingsPanel`. |
| `src/styles.css` | Design tokens first (light and dark), then one block per component. No CSS framework. |

## Invariants

These hold regardless of what a rule file or the UI says. Changes that weaken one need a strong reason and a test.

1. **`scan` is read-only.**
2. **`clean` only removes what a rule currently reports.** It re-runs discovery for the target and ignores any path that is not in the result. The UI sends back paths, but it cannot name new ones.
3. **Every path passes the shared path guard before removal.** It must resolve inside home or an allowed location. The guard excludes protected folders, app interiors and other owners' items outside home. Under `/Applications` it accepts whole `.app` bundles directly inside the folder.
4. **Patterns are validated at load time.** A bad built-in rule fails the test suite; a bad user rule is skipped with a warning.
5. **Symlinks are not followed** when measuring or deleting.
6. **Git worktrees are removed by git, without `--force`.**
7. **The user's own files only ever go to the trash.** That is `large-files` and every `personal` target. Items already in the Trash are deleted, since moving them again frees nothing.
8. **Read-only and Never clean paths are preserved.** Rule cleanup and the disk map also reject paths that contain or lie inside a preserved location.
9. **Unattended cleanup skips active items.** Menu bar and automatic cleanup also require the safe lane. CLI cleanup can include inactive caution items explicitly.
10. **Outside the home folder, only the user's own files are offered.** Files owned by root or another user are dropped during discovery.
11. **Without Full Disk Access, locked targets are skipped, not guessed at.** They are named in one advice entry instead.

## Extending

**A new tool:** add a rule file. See [RULES.md](RULES.md).

**A new strategy:** add a variant to `Strategy` in `rule.rs`, an arm in `discover::discover`, and, only if removal is special, an arm in `clean::remove`. Add a test in `crates/core/tests/engine.rs` and a row in RULES.md.

**A new front end:** depend on `nospace-core` and call `Registry::load`, `scan` and `clean`. Both take a progress callback. The report types serialize with serde.

## Decisions

- **Rules as data, not code.** Most contributions are "tool X keeps junk at path Y". A text file makes that a five-minute pull request that needs no Rust knowledge and is easy to review.
- **Sizes are disk blocks, hard links counted once.** This matches what deletion frees more closely than file lengths do. Caches that share files with live environments (uv, pnpm) can still free less than shown; their `impact` text says so.
- **Permanent delete is the default.** The point is to free space now, and `safe` items rebuild. Trash is a toggle for cautious runs. Removing an app follows the same toggle, since its settings stay and a reinstall picks them up.
- **Specific rules beat catch-alls.** A `fallback` target such as "every app cache" yields to any rule that knows the app, so the user sees "Spotify, Streaming cache" instead of a folder name.
- **Choices are keyed by path or by `rule/target`.** A whole row or a single folder can be trusted or hidden, and the key survives rule edits that keep the ids. Choices and settings are written to a temporary file and atomically replaced. A missing choices file means first use; an unreadable or malformed one pauses cleanup rather than silently discarding exclusions.
- **The watch is cheap.** Checking free space is one system call every 30 seconds. A scan runs only when an alert is due or the last scan is over an hour old.
- **Speed comes from parallel walks.** Home-folder searches, sizing and deletion all fan out across sub-folders with rayon, and a file is only inspected when the answer depends on it.
