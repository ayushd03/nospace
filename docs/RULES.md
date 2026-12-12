# Rule reference

A rule file describes one app or tool. It lives at `rules/<category>/<id>.toml` and is compiled into the app. The schema is defined in [`crates/core/src/rule.rs`](../crates/core/src/rule.rs); unknown fields are rejected.

## Rule

| Field | Required | Meaning |
|---|---|---|
| `id` | yes | Unique. Lowercase letters, digits and `-`. |
| `name` | yes | Shown in the UI. |
| `category` | yes | `system`, `app`, `browser`, `messaging`, `media`, `backup`, `cloud`, `game`, `virtual-machine`, `ide`, `package-manager`, `dev-tool`, `ai-model` or `project`. |
| `targets` | yes | One or more `[[targets]]` tables. |

## Target

A target is one thing the user can tick, such as "Download cache".

| Field | Required | Meaning |
|---|---|---|
| `id` | yes | Unique within the rule. |
| `name` | yes | Shown in the UI. |
| `safety` | no | `safe` or `caution` (see below). Default `caution`. |
| `impact` | yes | One or two sentences: what the user loses or has to redo. For a `report` target, what the user can do instead. |
| `paths` | yes | Path patterns per operating system. |
| `exclude` | no | Patterns, in the same form as `paths`, for matches to leave out. |
| `strategy` | no | How matches become removable items. Default `{ kind = "remove" }`. |
| `min_age_days` | no | Only offer items last modified at least this long ago. For `unused-apps`, how long an app must have gone unopened. Default `0`. |
| `show_recent` | no | Show recent items as active. Check the newest modification in the item's tree and, for project artifacts, the project and its direct children. Incomplete measurements count as active. Only an individual selection can include an active item. Not for `unused-apps`. Default `false`. |
| `fallback` | no | A catch-all, such as "every folder in `~/Library/Caches`". It only reports what no other rule reports, so a specific rule always wins. Default `false`. |
| `needs_full_disk_access` | no | macOS hides these paths until the user allows Full Disk Access. Without it the target is skipped and named in one "Needs you" entry. Default `false`. |
| `personal` | no | The user's own files, such as downloads, recordings or backups. Always moved to the Trash, whatever the delete mode. Default `false`. |

### Safety

- `safe`: the tool rebuilds or re-downloads it on its own, with no action from the user. Selected by default.
- `caution`: anything else. Large re-downloads, things the user may have created, anything that needs a manual step to restore. Never selected by default.

When unsure, use `caution`. The user can move a `caution` item or row to the safe lane with "Always clean", or hide it with "Never clean". Those choices live in `choices.json` in the config folder, and the command line respects them too.

### Paths

```toml
paths.all = ["~/.bun/install/cache"]              # every operating system
paths.macos = ["~/Library/Caches/pip"]
paths.linux = ["~/.cache/pip"]
paths.windows = ["${LOCALAPPDATA}/pip/Cache"]
```

- A pattern starts with `~/` or `${VAR}/`. Allowed variables: `LOCALAPPDATA`, `APPDATA`, `TEMP`, `TMPDIR`, `XDG_CACHE_HOME`, `XDG_DATA_HOME`, `SYSTEM_TEMP` (`/tmp` on macOS and Linux) and `APPLICATIONS` (`/Applications` on macOS). `SYSTEM_TEMP` and `APPLICATIONS` are fixed and never read from the environment. A pattern with an unset variable is skipped.
- Only `report` targets may use an absolute path, because nothing they match is removed.
- Under `${APPLICATIONS}` only a whole `.app` directly inside the folder can be removed. Outside the home folder, only files owned by the user are offered.
- `*` and `?` match within one path segment. `**` and `..` are not allowed.
- Use `/` as the separator on every operating system.
- A pattern may not name a protected folder as a whole (`~/Documents`, `~/Library/Caches`, `~/.config` and so on) or start with a bare wildcard (`~/*`). `${TMPDIR}/*`, `${TEMP}/*` and `${SYSTEM_TEMP}/*` are the only exceptions. Strategies other than `remove` and `keep-newest` are exempt, because they inspect each match before offering it.
- Each match becomes one row the user can tick. End a pattern with `/*` to list a folder's children separately, for example one row per downloaded model.

### Strategies

| `kind` | Extra fields | What it does |
|---|---|---|
| `remove` | none | Every match is removable. |
| `git-worktrees` | none | Keeps only matches that are linked git worktrees with no uncommitted changes. Removal goes through `git worktree remove`. |
| `keep-newest` | `keep` | Offers every match except the `keep` most recently modified. For versioned installs. |
| `project-artifacts` | `artifacts`, `max_depth` | Treats matches as folders to search. Finds each artifact `dir` whose project contains the `marker` file, skips projects touched within `min_age_days` (or marks them active with `show_recent`), and skips folders that contain git-tracked files. List a `dir` more than once to accept several markers. |
| `large-files` | `min_size_mb`, `max_depth` | Treats matches as folders to search. Offers single files of at least `min_size_mb` (minimum 10). Always removed to the trash. |
| `report` | `action`, `link`, `hide_size` | Read-only. Matches qualify for "Needs you" at 1 GB. Set `hide_size = true` when measured allocation is misleading, for example for shared APFS blocks. Give both an `action` label and an `x-apple.systempreferences:` link, or omit both. |
| `unused-apps` | none | Requires positive Spotlight evidence that both the last opening and date added are older than `min_age_days` (minimum 30). Skips running apps, Apple apps and bundles with an App Store receipt. If process discovery fails, nothing qualifies. macOS only. |
| `app-leftovers` | none | Matches are folders named after a bundle id, such as `com.example.App`. Offers those whose app, and every other app from the same vendor, is gone, and that still have a preferences file. macOS only. |

```toml
strategy = { kind = "keep-newest", keep = 2 }
strategy = { kind = "report", action = "Open Storage", link = "x-apple.systempreferences:com.apple.settings.Storage" }
```

## Checklist

1. Confirm the path on a real machine and note the operating system in your pull request.
2. Avoid folder names that can hold source. `dist` and `build` are deliberately not in the built-in list: vendored packages ship them.
3. Target the narrowest folder that holds only disposable data. Prefer `Tool/Cache` over `Tool`.
4. If an app keeps a database or index next to its files (Photos, Messages, Mail, music libraries), use `report` and point to the app's own way of freeing space. Deleting files behind an app's back can break it.
5. Write `impact` for someone who has never heard of the folder.
6. Run `cargo test -p nospace-core`. It loads and validates every rule.
7. Run `cargo run -p nospace -- scan` and check that the reported size looks right.
