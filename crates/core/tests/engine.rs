//! Scan and clean against a throwaway home folder.

use nospace_core::{
    clean, clean_bulk, clean_reviewed, scan, Choices, Env, Mode, Os, Registry, Safety, Selection,
};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use tempfile::TempDir;

fn registry(targets: &str) -> Registry {
    let text = format!("id = \"demo\"\nname = \"Demo\"\ncategory = \"app\"\n{targets}");
    Registry::from_sources([("demo.toml".to_string(), text)]).unwrap()
}

fn target(id: &str, path: &str, extra: &str) -> String {
    format!(
        "[[targets]]\nid = \"{id}\"\nname = \"T\"\nsafety = \"safe\"\nimpact = \"None.\"\npaths.all = [\"{path}\"]\n{extra}\n"
    )
}

fn write(path: &Path) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, vec![7u8; 2_000_000]).unwrap();
}

fn select(target_id: &str, paths: Vec<PathBuf>) -> Vec<Selection> {
    vec![Selection {
        rule_id: "demo".into(),
        target_id: target_id.into(),
        paths,
    }]
}

fn found(registry: &Registry, env: &Env) -> Vec<PathBuf> {
    scan(registry, env, &|_| {})
        .rules
        .into_iter()
        .flat_map(|rule| rule.targets)
        .flat_map(|target| target.items)
        .map(|item| item.path)
        .collect()
}

#[test]
fn scan_reports_and_clean_removes() {
    let home = TempDir::new().unwrap();
    let env = Env::new(Os::Linux, home.path());
    write(&home.path().join(".tool/cache/blob"));
    let registry = registry(&target("cache", "~/.tool/cache", ""));

    let report = scan(&registry, &env, &|_| {});
    assert!(report.size >= 2_000_000);
    let cache = home.path().join(".tool/cache");
    assert_eq!(found(&registry, &env), vec![cache.clone()]);

    let outcomes = clean(
        &registry,
        &env,
        &select("cache", vec![cache.clone()]),
        Mode::Delete,
        &|_| {},
    );
    assert!(outcomes[0].error.is_none(), "{:?}", outcomes[0].error);
    assert!(!cache.exists());
    assert!(home.path().join(".tool").exists());
}

#[test]
fn clean_refuses_paths_the_rule_does_not_report() {
    let home = TempDir::new().unwrap();
    let env = Env::new(Os::Linux, home.path());
    write(&home.path().join(".tool/cache/blob"));
    let keep = home.path().join("notes.txt");
    write(&keep);
    let registry = registry(&target("cache", "~/.tool/cache", ""));

    let outcomes = clean(
        &registry,
        &env,
        &select("cache", vec![keep.clone()]),
        Mode::Delete,
        &|_| {},
    );
    assert!(outcomes[0].error.is_some());
    assert!(keep.exists());

    let unknown = clean(
        &registry,
        &env,
        &select("nope", vec![keep.clone()]),
        Mode::Delete,
        &|_| {},
    );
    assert!(unknown[0].error.is_some());
}

#[cfg(unix)]
#[test]
fn clean_does_not_follow_symlinked_folders() {
    let home = TempDir::new().unwrap();
    let outside = TempDir::new().unwrap();
    let env = Env::new(Os::Linux, home.path());
    write(&outside.path().join("cache/precious"));
    std::os::unix::fs::symlink(outside.path(), home.path().join(".tool")).unwrap();
    let registry = registry(&target("cache", "~/.tool/cache", ""));

    let via_link = home.path().join(".tool/cache");
    let outcomes = clean(
        &registry,
        &env,
        &select("cache", vec![via_link]),
        Mode::Delete,
        &|_| {},
    );
    assert!(outcomes[0].error.is_some());
    assert!(outside.path().join("cache/precious").exists());
}

#[test]
fn keep_newest_spares_recent_versions() {
    let home = TempDir::new().unwrap();
    let env = Env::new(Os::Linux, home.path());
    for (version, age_days) in [("1.0", 30u64), ("1.1", 20), ("1.2", 10)] {
        let file = home.path().join(".tool/versions").join(version);
        write(&file);
        let time = std::time::SystemTime::now() - std::time::Duration::from_secs(age_days * 86_400);
        fs::File::options()
            .write(true)
            .open(&file)
            .unwrap()
            .set_modified(time)
            .unwrap();
    }
    let extra = r#"strategy = { kind = "keep-newest", keep = 2 }"#;
    let registry = registry(&target("old", "~/.tool/versions/*", extra));
    assert_eq!(
        found(&registry, &env),
        vec![home.path().join(".tool/versions/1.0")]
    );
}

#[test]
fn min_age_hides_recent_items() {
    let home = TempDir::new().unwrap();
    let env = Env::new(Os::Linux, home.path());
    write(&home.path().join(".tool/runs/today"));
    let registry = registry(&target("runs", "~/.tool/runs/*", "min_age_days = 7"));
    assert!(found(&registry, &env).is_empty());
}

#[test]
fn project_artifacts_need_a_marker_and_an_idle_project() {
    let home = TempDir::new().unwrap();
    let env = Env::new(Os::Linux, home.path());
    write(&home.path().join("code/app/package.json"));
    write(&home.path().join("code/app/node_modules/dep/index.js"));
    write(&home.path().join("code/notes/node_modules/readme"));
    let strategy = |days: u32| {
        format!(
            "min_age_days = {days}\n[targets.strategy]\nkind = \"project-artifacts\"\nartifacts = [{{ dir = \"node_modules\", marker = \"package.json\" }}]"
        )
    };

    let idle = registry(&target("builds", "~", &strategy(0)));
    assert_eq!(
        found(&idle, &env),
        vec![home.path().join("code/app/node_modules")]
    );

    let active = registry(&target("builds", "~", &strategy(30)));
    assert!(found(&active, &env).is_empty());
}

#[test]
fn git_worktrees_are_removed_only_when_clean() {
    let git = |dir: &Path, args: &[&str]| {
        let out = Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(args)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
    };
    let home = TempDir::new().unwrap();
    let env = Env::new(Os::Linux, home.path());
    let repo = home.path().join("repo");
    fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q"]);
    git(
        &repo,
        &[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            "init",
        ],
    );
    let trees = home.path().join(".agent/worktrees");
    fs::create_dir_all(&trees).unwrap();
    let (clean_tree, dirty_tree) = (trees.join("clean"), trees.join("dirty"));
    git(
        &repo,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "a",
            clean_tree.to_str().unwrap(),
        ],
    );
    git(
        &repo,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "b",
            dirty_tree.to_str().unwrap(),
        ],
    );
    write(&dirty_tree.join("unsaved.txt"));

    let extra = r#"strategy = { kind = "git-worktrees" }"#;
    let registry = registry(&target("trees", "~/.agent/worktrees/*", extra));
    let trees_target = registry.target("demo", "trees").unwrap();
    assert_eq!(
        nospace_core::discover(&env, trees_target),
        vec![clean_tree.clone()]
    );

    let both = select("trees", vec![clean_tree.clone(), dirty_tree.clone()]);
    let outcomes = clean(&registry, &env, &both, Mode::Delete, &|_| {});
    assert!(outcomes[0].error.is_none(), "{:?}", outcomes[0].error);
    assert!(outcomes[1].error.is_some());
    assert!(!clean_tree.exists());
    assert!(dirty_tree.join("unsaved.txt").exists());
}

#[test]
fn artifact_search_skips_unverifiable_repositories_and_finds_nested_projects() {
    let home = TempDir::new().unwrap();
    let env = Env::new(Os::Linux, home.path());
    let root = home.path();
    write(&root.join("broken/Cargo.toml"));
    write(&root.join("broken/target/debug/app"));
    fs::write(root.join("broken/.git"), "gitdir: missing").unwrap();
    write(&root.join("nested/Cargo.toml"));
    write(&root.join("nested/target/.git/config"));
    let project = root.join("target/example");
    write(&project.join("Cargo.toml"));
    write(&project.join("target/debug/app"));
    let extra = r#"strategy = { kind = "project-artifacts", artifacts = [{ dir = "target", marker = "Cargo.toml" }] }"#;
    let registry = registry(&target("builds", "~", extra));
    assert_eq!(found(&registry, &env), vec![project.join("target")]);
}

#[test]
fn project_artifacts_skip_folders_with_tracked_files() {
    let home = TempDir::new().unwrap();
    let env = Env::new(Os::Linux, home.path());
    let repo = home.path().join("code/action");
    write(&repo.join("package.json"));
    write(&repo.join("dist/index.js"));
    write(&repo.join("node_modules/dep/index.js"));
    for args in [&["init", "-q"][..], &["add", "package.json", "dist"]] {
        let out = Command::new("git")
            .arg("-C")
            .arg(&repo)
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success());
    }
    let extra = "[targets.strategy]\nkind = \"project-artifacts\"\nartifacts = [{ dir = \"dist\", marker = \"package.json\" }, { dir = \"node_modules\", marker = \"missing.json\" }, { dir = \"node_modules\", marker = \"package.json\" }]";
    let registry = registry(&target("builds", "~", extra));
    assert_eq!(found(&registry, &env), vec![repo.join("node_modules")]);
}

#[test]
fn large_files_are_found_above_the_size_limit() {
    let home = TempDir::new().unwrap();
    let env = Env::new(Os::Linux, home.path());
    let big = home.path().join("Movies/render.mov");
    fs::create_dir_all(big.parent().unwrap()).unwrap();
    fs::write(&big, vec![1u8; 11_000_000]).unwrap();
    write(&home.path().join("Movies/small.mov"));
    write(&home.path().join(".hidden/huge.bin"));
    let extra = r#"strategy = { kind = "large-files", min_size_mb = 10 }"#;
    let registry = registry(&target("big", "~", extra));
    assert_eq!(found(&registry, &env), vec![big]);

    let too_small = r#"strategy = { kind = "large-files", min_size_mb = 1 }"#;
    let text = format!(
        "id = \"demo\"\nname = \"Demo\"\ncategory = \"app\"\n{}",
        target("big", "~", too_small)
    );
    assert!(nospace_core::parse_rule("demo.toml", &text).is_err());
}

#[test]
fn report_selects_everything_at_one_safety_level() {
    let home = TempDir::new().unwrap();
    write(&home.path().join("cache/a.bin"));
    write(&home.path().join("models/b.bin"));
    let caution = target("models", "~/models", "").replace("\"safe\"", "\"caution\"");
    let registry = registry(&(target("cache", "~/cache", "") + &caution));
    let env = Env::new(Os::current(), home.path().to_path_buf());
    let report = scan(&registry, &env, &|_| {});

    let safe = report.selections(Safety::Safe);
    assert_eq!(safe.len(), 1);
    assert_eq!(safe[0].paths, vec![home.path().join("cache")]);
    assert_eq!(
        report.size_of(Safety::Safe) + report.size_of(Safety::Caution),
        report.size
    );

    let outcomes = clean(&registry, &env, &safe, Mode::Delete, &|_| {});
    assert_eq!(report.freed(&outcomes), report.size_of(Safety::Safe));
    assert!(!home.path().join("cache").exists());
    assert!(home.path().join("models/b.bin").exists());
}

fn rules(sources: &[(&str, &str)]) -> Registry {
    Registry::from_sources(sources.iter().map(|(id, targets)| {
        (
            format!("{id}.toml"),
            format!("id = \"{id}\"\nname = \"{id}\"\ncategory = \"app\"\n{targets}"),
        )
    }))
    .unwrap()
}

#[test]
fn fallback_targets_yield_to_specific_rules() {
    let home = TempDir::new().unwrap();
    let env = Env::new(Os::Linux, home.path());
    for file in [
        ".cache/tool/a",
        ".cache/other/a",
        ".cache/vendor/app/a",
        ".cache/vendor/b",
    ] {
        write(&home.path().join(file));
    }
    let registry = rules(&[
        ("all", &target("all", "~/.cache/*", "fallback = true")),
        ("tool", &target("tool", "~/.cache/tool", "")),
        ("app", &target("app", "~/.cache/vendor/app", "")),
    ]);
    let mut paths = found(&registry, &env);
    paths.sort();
    let cache = home.path().join(".cache");
    assert_eq!(
        paths,
        vec![
            cache.join("other"),
            cache.join("tool"),
            cache.join("vendor/app")
        ]
    );
}

#[test]
fn exact_duplicates_are_counted_once() {
    let home = TempDir::new().unwrap();
    let env = Env::new(Os::Linux, home.path());
    write(&home.path().join(".tool/cache/a"));
    let registry = rules(&[
        ("one", &target("t", "~/.tool/cache", "")),
        ("two", &target("t", "~/.tool/*", "")),
    ]);
    let report = scan(&registry, &env, &|_| {});
    assert_eq!(
        found(&registry, &env),
        vec![home.path().join(".tool/cache")]
    );
    assert_eq!(report.rules.len(), 1);
}

#[test]
fn exclude_leaves_matches_out() {
    let home = TempDir::new().unwrap();
    let env = Env::new(Os::Linux, home.path());
    write(&home.path().join(".cache/keep.me/a"));
    write(&home.path().join(".cache/other/a"));
    let extra = r#"exclude = ["~/.cache/keep.*"]"#;
    let registry = registry(&target("all", "~/.cache/*", extra));
    assert_eq!(
        found(&registry, &env),
        vec![home.path().join(".cache/other")]
    );
}

#[test]
fn locked_targets_are_skipped_and_named() {
    let home = TempDir::new().unwrap();
    let mut env = Env::new(Os::Linux, home.path());
    env.full_disk_access = false;
    write(&home.path().join(".private/a"));
    let registry = registry(&target(
        "private",
        "~/.private",
        "needs_full_disk_access = true",
    ));
    let report = scan(&registry, &env, &|_| {});
    assert!(report.rules.is_empty());
    let notice = report
        .advice
        .iter()
        .find(|advice| advice.id == "full-disk-access")
        .expect("a notice names what was skipped");
    assert!(notice.detail.contains("Demo"));
    assert!(notice.link.is_some());
}

#[test]
fn report_targets_are_measured_but_never_cleaned() {
    let home = TempDir::new().unwrap();
    let env = Env::new(Os::Linux, home.path());
    let library = home.path().join("Pictures/library");
    write(&library.join("photo"));
    let registry = registry(&target(
        "library",
        "~/Pictures/library",
        r#"strategy = { kind = "report" }"#,
    ));
    // Too small to mention, and never a row the user could tick.
    let report = scan(&registry, &env, &|_| {});
    assert!(report.rules.is_empty() && report.advice.is_empty());
    let outcomes = clean(
        &registry,
        &env,
        &select("library", vec![library.clone()]),
        Mode::Delete,
        &|_| {},
    );
    assert!(outcomes[0].error.is_some());
    assert!(library.join("photo").exists());
}

#[test]
fn choices_hide_items_and_move_others_to_the_safe_lane() {
    let home = TempDir::new().unwrap();
    let env = Env::new(Os::Linux, home.path());
    for file in ["cache/a", "models/one/a", "models/two/a"] {
        write(&home.path().join(file));
    }
    let caution = target("models", "~/models/*", "").replace("\"safe\"", "\"caution\"");
    let registry = registry(&(target("cache", "~/cache", "") + &caution));
    let mut report = scan(&registry, &env, &|_| {});
    let models = home.path().join("models");

    let mut choices = Choices::default();
    let label = String::from("label");
    choices.never.insert("demo/cache".into(), label.clone());
    choices
        .always
        .insert(models.join("one").display().to_string(), label);
    report.apply(&choices);

    let safe = report.selections(Safety::Safe);
    assert_eq!(safe.len(), 1);
    assert_eq!(safe[0].paths, vec![models.join("one")]);
    assert_eq!(
        report.selections(Safety::Caution)[0].paths,
        vec![models.join("two")]
    );
    assert_eq!(
        report.size,
        report.size_of(Safety::Safe) + report.size_of(Safety::Caution)
    );
}

#[test]
fn applications_only_give_up_whole_apps() {
    let home = TempDir::new().unwrap();
    let apps = TempDir::new().unwrap();
    let mut env = Env::new(Os::Macos, home.path());
    env.vars
        .insert("APPLICATIONS".into(), apps.path().to_path_buf());
    fs::create_dir_all(apps.path().join("Tool.app/Contents")).unwrap();
    fs::create_dir_all(apps.path().join("Utilities")).unwrap();
    let check = |path: &Path| nospace_core::safety::check_deletable(&env, path);
    assert!(check(&apps.path().join("Tool.app")).is_ok());
    assert!(check(&apps.path().join("Tool.app/Contents")).is_err());
    assert!(check(&apps.path().join("Utilities")).is_err());
}

/// Speed check, not a correctness test: `cargo test --release -- --ignored --nocapture`.
#[test]
#[ignore]
fn bench_size_and_delete() {
    let home = tempfile::tempdir().unwrap();
    for name in ["a", "b"] {
        for dir in 0..80 {
            let folder = home.path().join(name).join(format!("d{dir}/x/y"));
            fs::create_dir_all(&folder).unwrap();
            for file in 0..250 {
                fs::write(folder.join(format!("f{file}")), b"0123456789").unwrap();
            }
        }
    }
    let start = std::time::Instant::now();
    let size = nospace_core::size_of(&home.path().join("a"));
    println!("size_of 20k files: {:?} ({size} bytes)", start.elapsed());
    let start = std::time::Instant::now();
    fs::remove_dir_all(home.path().join("a")).unwrap();
    println!("std remove_dir_all 20k files: {:?}", start.elapsed());
    let registry = registry(&target("b", "~/b", ""));
    let env = Env::new(Os::current(), home.path().to_path_buf());
    let start = std::time::Instant::now();
    let outcomes = clean(
        &registry,
        &env,
        &select("b", vec![home.path().join("b")]),
        Mode::Delete,
        &|_| {},
    );
    println!("clean 20k files: {:?}", start.elapsed());
    assert!(outcomes.iter().all(|outcome| outcome.error.is_none()));
}

#[test]
fn absolute_patterns_resolve() {
    // Report targets such as the staged macOS update live outside home.
    let home = TempDir::new().unwrap();
    let outside = TempDir::new().unwrap();
    let file = outside.path().join("update.dmg");
    write(&file);
    let env = Env::new(Os::Linux, home.path());
    let pattern = format!("{}/*.dmg", outside.path().display());
    assert_eq!(env.resolve(&[pattern]), vec![file]);
}

#[test]
fn show_recent_labels_instead_of_hiding() {
    let home = TempDir::new().unwrap();
    let env = Env::new(Os::Linux, home.path());
    write(&home.path().join("code/app/Cargo.toml"));
    write(&home.path().join("code/app/target/debug/app"));
    let registry = registry(&target(
        "builds",
        "~",
        "min_age_days = 30\nshow_recent = true\n[targets.strategy]\nkind = \"project-artifacts\"\nartifacts = [{ dir = \"target\", marker = \"Cargo.toml\" }]",
    ));
    let mut report = scan(&registry, &env, &|_| {});
    let item = &report.rules[0].targets[0].items[0];
    assert_eq!(item.path, home.path().join("code/app/target"));
    assert!(item.recent && item.modified.is_some());
    // The target says "safe", but an active project is never preselected.
    assert_eq!(item.safety, Safety::Caution);

    // Nor does "always clean" make it safe for unattended cleaning.
    let mut choices = Choices::default();
    choices.always.insert("demo/builds".into(), String::new());
    report.apply(&choices);
    assert!(report.selections(Safety::Safe).is_empty());
    // And bulk cleaning of everything to review, as `clean --include-caution` does, skips it.
    assert!(report.selections(Safety::Caution).is_empty());

    // It can still be cleaned when the user ticks it.
    let selections = select("builds", vec![item_path(&report)]);
    let outcomes = clean(&registry, &env, &selections, Mode::Delete, &|_| {});
    assert!(outcomes[0].error.is_none(), "{outcomes:?}");
}

fn item_path(report: &nospace_core::Report) -> PathBuf {
    report.rules[0].targets[0].items[0].path.clone()
}

#[test]
fn bulk_clean_rechecks_when_an_item_becomes_active() {
    let home = TempDir::new().unwrap();
    let env = Env::new(Os::Linux, home.path());
    let cache = home.path().join("cache");
    write(&cache);
    fs::File::open(&cache)
        .unwrap()
        .set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(2 * 86_400))
        .unwrap();
    let registry = registry(&target(
        "cache",
        "~/cache",
        "min_age_days = 1\nshow_recent = true",
    ));
    let stale = scan(&registry, &env, &|_| {}).selections(Safety::Safe);
    assert_eq!(stale[0].paths, vec![cache.clone()]);

    write(&cache);
    for level in [Safety::Safe, Safety::Caution] {
        let outcomes = clean_bulk(&registry, &env, &stale, Mode::Delete, level, &|_| {});
        assert!(outcomes[0]
            .error
            .as_deref()
            .unwrap()
            .contains("recently active"));
        assert!(cache.exists());
    }
    let outcome = clean_reviewed(
        &registry,
        &env,
        &stale,
        &HashSet::new(),
        Mode::Delete,
        &|_| {},
    );
    assert!(outcome[0]
        .error
        .as_deref()
        .unwrap()
        .contains("recently active"));
    assert!(cache.exists());
    let outcome = clean_reviewed(
        &registry,
        &env,
        &stale,
        &HashSet::from([cache.clone()]),
        Mode::Delete,
        &|_| {},
    );
    assert!(outcome[0].error.is_none());
    assert!(!cache.exists());
}

#[test]
fn never_clean_guards_overlapping_rules_and_disk_map_entries() {
    let home = TempDir::new().unwrap();
    let env = Env::new(Os::Linux, home.path());
    let parent = home.path().join("project");
    let keep = parent.join("keep");
    let child = keep.join("file");
    write(&child);
    let rules = registry(
        &(target("parent", "~/project", "")
            + &target("keep", "~/project/keep", "min_age_days = 90")
            + &target("child", "~/project/keep/file", "")),
    );
    for key in [keep.display().to_string(), "demo/keep".into()] {
        let mut choices = Choices::default();
        choices.never.insert(key, "Keep".into());
        let registry = rules.with_folders(&env, &choices);
        assert!(found(&registry, &env).is_empty());
        for (target, path) in [("parent", &parent), ("child", &child)] {
            let outcomes = clean(
                &registry,
                &env,
                &select(target, vec![path.clone()]),
                Mode::Delete,
                &|_| {},
            );
            assert!(outcomes[0].error.is_some(), "{outcomes:?}");
        }
        let map = nospace_core::map::breakdown(&registry, &env, Some(home.path())).unwrap();
        assert!(
            !map.entries
                .iter()
                .find(|entry| entry.path == parent)
                .unwrap()
                .deletable
        );
        assert!(child.exists());
    }
}

#[test]
#[cfg(unix)]
fn recent_render_in_an_old_tree_blocks_bulk_removal() {
    use std::time::{Duration, SystemTime};
    let home = TempDir::new().unwrap();
    let env = Env::new(Os::Linux, home.path());
    let folder = home.path().join("output");
    let render = folder.join("episode/final/movie.mp4");
    write(&render);
    let old = SystemTime::now() - Duration::from_secs(10 * 86_400);
    for path in render.ancestors().take(4) {
        fs::File::open(path).unwrap().set_modified(old).unwrap();
    }
    let registry = registry(&target(
        "renders",
        "~/output",
        "min_age_days = 2\nshow_recent = true",
    ));
    let before = scan(&registry, &env, &|_| {}).selections(Safety::Safe);
    assert_eq!(before.len(), 1);
    write(&render);
    assert!(scan(&registry, &env, &|_| {})
        .selections(Safety::Safe)
        .is_empty());
    let outcomes = nospace_core::clean_bulk(
        &registry,
        &env,
        &before,
        Mode::Delete,
        Safety::Safe,
        &|_| {},
    );
    assert!(outcomes[0].error.is_some());
    assert!(render.is_file());
}

#[test]
fn tracked_folders_offer_their_contents() {
    let home = TempDir::new().unwrap();
    let env = Env::new(Os::Linux, home.path());
    let renders = home.path().join("videos/renders");
    write(&renders.join("episode-1.mp4"));
    let mut choices = Choices::default();
    choices
        .folders
        .insert(renders.display().to_string(), "renders".into());
    choices.folders.insert("/etc".into(), "etc".into());
    let registry = Registry::builtin().unwrap().with_folders(&env, &choices);
    assert_eq!(registry.warnings.len(), 1, "{:?}", registry.warnings);

    let report = scan(&registry, &env, &|_| {});
    let rule = report
        .rules
        .iter()
        .find(|rule| rule.id == "tracked-folders")
        .expect("tracked folder scanned");
    let item = &rule.targets[0].items[0];
    assert_eq!(item.path, renders.join("episode-1.mp4"));
    // Written just now, so marked active.
    assert!(item.recent);
}

#[cfg(unix)]
#[test]
fn tracking_refuses_protected_folders_and_aliases() {
    use std::os::unix::fs::symlink;

    let fixtures = TempDir::new().unwrap();
    let home = fixtures.path().join("home");
    let env = Env::new(Os::Linux, &home);
    let outside = fixtures.path().join("outside");
    let caches = home.join("Library/Caches");
    let library = home.join("data/managed");
    let project = home.join("projects/work");
    for path in [&outside, &caches, &project, &library.join("inner")] {
        fs::create_dir_all(path).unwrap();
    }
    symlink(&outside, home.join("external")).unwrap();
    symlink(home.join("projects"), home.join("alias")).unwrap();
    let rules = registry(&target(
        "managed",
        "~/data/managed",
        r#"strategy = { kind = "report" }"#,
    ));
    let mut choices = Choices::default();
    for path in [
        caches,
        library.join("inner"),
        library,
        home.join("external"),
        home.join("alias/work"),
        home.join("../outside"),
    ] {
        choices
            .folders
            .insert(path.display().to_string(), "folder".into());
    }
    choices
        .folders
        .insert(project.display().to_string(), "project".into());
    let registry = rules.with_folders(&env, &choices);
    assert_eq!(registry.warnings.len(), 6, "{:?}", registry.warnings);
    let tracked = registry
        .rules()
        .iter()
        .find(|rule| rule.id == "tracked-folders")
        .unwrap();
    assert_eq!(tracked.targets.len(), 1);
    assert_eq!(tracked.targets[0].name, "project");
}

#[test]
fn map_streams_volume_roots_but_not_individual_files() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let home = TempDir::new().unwrap();
    let env = Env::new(Os::Windows, home.path());
    let registry = Registry::default();
    write(&home.path().join("one"));
    write(&home.path().join("two"));
    let calls = AtomicUsize::new(0);
    let count = |entry: &nospace_core::map::Entry| {
        assert_eq!(entry.path, env.home);
        calls.fetch_add(1, Ordering::Relaxed);
    };
    let roots = nospace_core::map::breakdown_with_progress(&registry, &env, None, &count).unwrap();
    assert_eq!(roots.entries.len(), 1);
    assert_eq!(calls.load(Ordering::Relaxed), 1);
    let files =
        nospace_core::map::breakdown_with_progress(&registry, &env, Some(home.path()), &count)
            .unwrap();
    assert_eq!(files.entries.len(), 2);
    assert_eq!(calls.load(Ordering::Relaxed), 1);
}

#[test]
fn map_measures_children_largest_first() {
    let home = TempDir::new().unwrap();
    let env = Env::new(Os::Linux, home.path());
    write(&home.path().join("big/a"));
    write(&home.path().join("big/b"));
    write(&home.path().join("small"));
    let entries = nospace_core::map::breakdown(&Registry::default(), &env, Some(home.path()))
        .unwrap()
        .entries;
    assert_eq!(entries[0].path, home.path().join("big"));
    assert!(entries[0].is_dir && entries[0].trackable && entries[0].deletable);
    assert!(entries[0].size > entries[1].size);
    assert!(!entries[1].trackable, "a file cannot be tracked");
}

#[test]
fn map_distinguishes_unreadable_paths_from_empty_folders() {
    let home = TempDir::new().unwrap();
    let env = Env::new(Os::Linux, home.path());
    let registry = Registry::default();
    let empty = nospace_core::map::breakdown(&registry, &env, Some(home.path())).unwrap();
    assert!(empty.entries.is_empty() && !empty.incomplete);
    let removed = home.path().join("missing");
    assert!(nospace_core::map::breakdown(&registry, &env, Some(&removed)).is_err());
}

#[cfg(unix)]
#[test]
fn map_counts_hard_links_across_sibling_folders_once() {
    let home = TempDir::new().unwrap();
    let env = Env::new(Os::Linux, home.path());
    let original = home.path().join("a/file");
    let duplicate = home.path().join("b/copy");
    write(&original);
    fs::create_dir(duplicate.parent().unwrap()).unwrap();
    fs::hard_link(&original, &duplicate).unwrap();
    let result =
        nospace_core::map::breakdown(&Registry::default(), &env, Some(home.path())).unwrap();
    let previous_total = nospace_core::size_of(&home.path().join("a"))
        + nospace_core::size_of(&home.path().join("b"));
    assert_eq!(
        result.entries.iter().map(|entry| entry.size).sum::<u64>(),
        previous_total - nospace_core::size_of(&original),
    );
}
