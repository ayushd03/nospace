<h1 align="center">nospace</h1>

<p align="center">
  <b>Your disk is full again. Get it back in one click, and hear about it before it happens next time.</b>
</p>

<p align="center">
  An open-source disk cleaner for the Mac. It finds caches, leftovers of removed apps, apps you never open<br>
  and forgotten files, shows exactly what it would remove, and keeps watch from the menu bar.
</p>

<p align="center">
  <a href="https://github.com/ayushd03/nospace/stargazers"><img src="https://img.shields.io/github/stars/ayushd03/nospace?style=flat&color=1f9d47" alt="GitHub stars"></a>
  <a href="https://github.com/ayushd03/nospace/actions/workflows/ci.yml"><img src="https://github.com/ayushd03/nospace/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue" alt="MIT license"></a>
  <img src="https://img.shields.io/badge/macOS-11%2B-black" alt="macOS 11 or newer">
</p>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/demo-dark.gif">
    <img src="docs/images/demo-light.gif" alt="nospace finding caches, old backups and unused apps, cleaning them, and free space rising from 18.7 GB to 57.5 GB" width="820">
  </picture>
</p>

```sh
curl -fsSL https://raw.githubusercontent.com/ayushd03/nospace/main/install.sh | sh
```

## Why

A Mac fills up without telling you. Browser and app caches, an iPhone backup from two phones ago, apps you tried once, the data apps leave behind after you delete them, video calls saved to disk, and a Downloads folder full of installers. On a developer's Mac add package caches, Xcode's DerivedData, `node_modules` in projects you stopped touching, model downloads and what coding agents leave behind. "System Data" in Storage settings doesn't say which of it is safe to remove, and most cleaners ask you to trust a closed binary with `rm`.

nospace knows where 91 apps and tools keep data you can get back, sorts what it finds by how safe it is to remove, and deletes nothing until you say so.

## What you get

| | |
|---|---|
| **Three lanes, one screen** | **Safe to clean** is ticked for you: caches that rebuild themselves. **Review first** is yours to decide: old backups, apps you don't use, leftovers, large old files, models. **Needs you** is space only you or macOS can release, such as a big Photos library or a downloaded macOS update, with a button that takes you there. |
| **It learns what you trust** | Mark items "Always clean" and they move to the safe lane when inactive. "Never clean" also protects them from overlapping cleanup rules and the disk map. Manage your choices in Settings. |
| **Active work, shown but never ticked** | Build folders, Claude Code scratch files and large files you touched recently are listed with an "active" label and how long ago you used them. They are never ticked for you or cleaned unattended, so you can clear a project's `target` the moment you are done with it instead of waiting 30 days. |
| **A disk map** | Browse readable folders on your home volume by size. Each folder shows how much inactive space nospace already offers inside it. Move eligible files and folders to the Trash directly. |
| **Folders you track** | Pin an eligible folder in your home directory, such as your video renders. Its contents appear after each scan and go to the Trash when cleaned. |
| **Apps you never open** | Spotlight knows when you last opened each app. Apps unused for 90 days are listed, never the ones running or installed by macOS or the App Store. |
| **Leftovers of removed apps** | Settings, caches and sandboxes whose app is gone, matched by bundle id against every installed app. |
| **A storage bar** | See measured free space and how much disk space the selected items occupy. |
| **A watch from the menu bar** | Set an alert level. nospace tells you when free space drops below it, or falls by 5 GB within ten minutes, and names what grew. |
| **One-click cleanup** | "Clean Safe Items" in the menu bar clears rebuildable caches without opening the window. It can also run by itself when space is low. |
| **Small and private** | A native app of about 5 MB per architecture, with a Rust engine. A full scan takes a few seconds. No telemetry, no network access, no account. |
| **Full Disk Access only when it helps** | Everything works without it. Places macOS locks (the Trash, Mail, Messages, Safari) are named in one entry with a button to allow access. |
| **A command line too** | The same engine as `nospace scan` and `nospace clean`, for servers and scripts. |

<p align="center">
  <img src="docs/images/watch.png" alt="The settings panel: alert level, automatic cleaning, delete or trash, and your always-clean and never-clean choices" width="720">
</p>

## Install

**macOS app** (Apple silicon and Intel):

```sh
curl -fsSL https://raw.githubusercontent.com/ayushd03/nospace/main/install.sh | sh
```

This puts `nospace.app` in `/Applications` and opens it. You can also take the `.dmg` from [Releases](https://github.com/ayushd03/nospace/releases); builds are not notarized yet, so macOS will ask you to allow the app in System Settings → Privacy & Security the first time. The install script avoids that prompt.

**Command line** (macOS and Linux, needs [Rust](https://rustup.rs)):

```sh
cargo install --git https://github.com/ayushd03/nospace nospace
```

### From source

Needs Rust and Node.js 20 or newer. On Linux, also the [Tauri system packages](https://tauri.app/start/prerequisites/).

```sh
git clone https://github.com/ayushd03/nospace
cd nospace/apps/desktop
npm install
npm run tauri dev      # run the app
npm run tauri build    # build it into target/release/bundle
```

## How it keeps your data safe

- **Scanning never deletes.** Manual cleanup asks for confirmation. Menu-bar cleanup and optional low-space automation use the safe lane, including your Always clean choices.
- **Saved exclusions survive interrupted writes.** If nospace cannot read an existing `choices.json`, it pauses cleanup. Repair or restore that file and restart nospace.
- **Two safety levels.** `safe` items rebuild on their own and start ticked. `caution` items start unticked and say what you would lose. Only your own "Always clean" choice moves something into the safe lane.
- **Rules cannot reach outside known locations.** A rule may only name paths under your home folder, a temporary folder or `/Applications`, and never a whole folder such as `~/Documents` or `~/Library/Caches`. This is checked when rules load and again before each delete.
- **Apps are removed whole or not at all.** Nothing inside an app bundle is touched, and outside your home folder only files you own are offered.
- **Cleanup re-checks every path.** The clean list and CLI re-run discovery. The disk map can move one eligible item to the Trash at a time. Protected folders, read-only libraries and Never clean choices are respected throughout.
- **Active work requires individual selection.** Bulk checkboxes, Always clean, disk map chips and CLI cleanup skip active items. The menu bar and automatic cleanup recheck recency before removing safe items.
- **Git decides for worktrees.** They go through `git worktree remove` without `--force`, which refuses when there are uncommitted changes.
- **Your own files go to the Trash.** Large files, downloads, backups, recordings and virtual machines are never deleted outright, whatever the delete mode. Emptying the Trash is the one exception, and it says so.
- **Some space is reported for you to manage.** Use the app or system setting in the advice to manage Photos, Messages, iCloud Drive, game libraries and pending macOS updates. A staged macOS update can share APFS blocks, so its advice omits the size.
- **Build folders with committed files are left alone.** A `coverage` or `target` folder that git tracks is treated as source.
- **Symlinks are never followed.**

The rules behind each of these are listed in [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md#invariants) and covered by tests.

## What it knows about

91 built-in rules, each a small text file in [`rules/`](rules):

| Category | What it finds |
|---|---|
| System | The Trash, temporary files older than a week, old logs, installers and disk images in Downloads, large files (recent ones marked active), a downloaded macOS update |
| Apps | Apps not opened in 90 days, old macOS installers, leftovers of removed apps, caches of apps that have no rule of their own, web caches of Electron apps, Microsoft Office, app updaters |
| Browsers | Safari, Chrome, Firefox, Edge, Brave, Arc, Opera, Vivaldi, DuckDuckGo, Chromium |
| Messaging and mail | Mail attachments, Messages, Slack, Discord, Microsoft Teams, Zoom (and old recordings), WhatsApp, Telegram |
| Photos, music and video | Photos, Apple Music, Podcasts, Spotify, Adobe media cache, Final Cut Pro, iMovie, DaVinci Resolve, GarageBand and Logic sound libraries, old screenshots and screen recordings |
| iPhone and iPad | Device backups, downloaded software updates |
| Cloud storage | iCloud Drive, Dropbox, OneDrive |
| Games | Steam, Epic Games, CrossOver |
| Virtual machines | Parallels, VMware Fusion, UTM, VirtualBox, Docker Desktop |
| For developers | Coding agents (Claude Code, Codex, T3 Code, Antigravity), finished git worktrees, browser test tools, 16 package managers, Xcode and 5 other IDEs, 7 AI model stores, `node_modules`, `target`, `.venv` and similar in projects idle for 30 days |

[docs/RULES.md](docs/RULES.md) has the details, and `nospace rules` lists them all.

### What it never does

- Strip language files or architectures out of apps, or edit app bundles in any other way.
- Delete inside the Photos, Messages or Mail libraries. Those apps keep their own records and can break.
- "Free up RAM", run maintenance scripts, or "repair permissions". macOS handles these itself.
- Clean anything that belongs to another user.

## Teach it a new tool

A rule is one TOML file. No code changes are needed:

```toml
id = "bun"
name = "Bun"
category = "package-manager"

[[targets]]
id = "cache"
name = "Install cache"
safety = "safe"
impact = "Packages download again on the next install."
paths.all = ["~/.bun/install/cache"]
```

Put it in `rules/<category>/` and run `cargo test -p nospace-core`. [docs/RULES.md](docs/RULES.md) lists every field, and [CONTRIBUTING.md](CONTRIBUTING.md) covers the workflow.

For rules that only make sense on your machine, drop the same kind of file into your personal rules folder (`~/Library/Application Support/nospace/rules` on macOS, `~/.config/nospace/rules` on Linux). No rebuild needed.

## Command line

```sh
nospace scan                      # show what can be removed
nospace clean                     # list what would go (deletes nothing)
nospace clean --yes               # delete everything marked safe
nospace clean --yes --rule uv     # only one rule
nospace clean --yes --include-caution --rule leftovers   # also inactive caution items, one rule
nospace rules                     # list all rules
```

## Platform status

| Platform | Status |
|---|---|
| macOS | Built and tested. A few app rules are written from the app's documentation and still need checking on a Mac that has the app. |
| Linux | The engine and command line are tested in CI. Rule paths are written but not yet verified on real machines. |
| Windows | Rule paths are written but unverified. Treat as experimental. |

Help verifying Linux and Windows rules is the most useful contribution right now.

## Roadmap

- Notarized macOS builds and a Homebrew cask
- A `command` strategy for tools with their own cleanup (`docker system prune`, `brew cleanup`, `xcrun simctl delete unavailable`)
- Duplicate files in Downloads, Documents and Desktop, for review
- Verified Linux and Windows rules, then desktop builds for both

## Contributing

New rules are the easiest way in: one file, no Rust needed. If an app you use isn't listed, that's a rule waiting to be written. See [CONTRIBUTING.md](CONTRIBUTING.md). If nospace gave you your disk back, a star helps other people find it.

## License

[MIT](LICENSE)
