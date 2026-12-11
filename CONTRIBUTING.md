# Contributing

Thanks for helping. The most valuable contributions are new rules, checking existing rules on a Mac that has the app, and verifying rules on Linux and Windows.

## Setup

```sh
git clone https://github.com/ayushd03/nospace
cd nospace
cargo test -p nospace-core -p nospace   # engine and CLI
cd apps/desktop && npm install && npm run tauri dev   # desktop app
```

## Add or fix a rule

1. Create or edit `rules/<category>/<id>.toml`. [docs/RULES.md](docs/RULES.md) lists every field.
2. Run `cargo test -p nospace-core`. It validates every rule.
3. Run `cargo run -p nospace -- scan` and check the result on your machine.
4. Open a pull request and say which operating system you checked on.

Rules for things that do not rebuild on their own must use `safety = "caution"`.

## Change the engine or UI

Read [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) first, especially the invariants. Then:

- Keep cleanup logic in `crates/core`. Front ends only call it.
- Add a test in `crates/core/tests/` for any change to discovery, deletion or safety checks.
- Before pushing, run:

  ```sh
  cargo fmt --all
  cargo clippy --workspace --all-targets -- -D warnings
  cargo test -p nospace-core -p nospace
  (cd apps/desktop && npm run build)
  ```

## Scope

nospace removes data that apps and tools can recreate, and lists things for you to review: apps you don't use, leftovers of removed apps, old backups and large old files. It does not edit app bundles, delete inside app libraries such as Photos or Messages, or select personal files on its own. In the background it only watches free space; anything it removes unattended comes from the safe lane. Features outside that scope are likely to be declined, so open an issue before starting large work.
