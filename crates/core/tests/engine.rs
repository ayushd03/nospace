//! Scan and clean against a throwaway home folder.

use nospace_core::{clean, scan, Choices, Env, Mode, Os, Registry, Safety, Selection};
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
