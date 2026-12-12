//! The gate for rule contributions: every built-in rule must load and validate.

use nospace_core::{parse_rule, Registry};

#[test]
fn manual_installs_and_user_history_are_not_automatic_cleanup() {
    let registry = Registry::builtin().unwrap();
    for (rule, target, personal) in [
        ("playwright", "browsers", false),
        ("cypress", "binaries", false),
        ("puppeteer", "browsers", false),
        ("maestro", "test-runs", true),
        ("antigravity", "old-conversations", true),
        ("leftovers", "containers", true),
        ("leftovers", "library", true),
        ("jetbrains", "caches", true),
        ("android-studio", "caches", true),
        ("android-studio", "emulators", true),
    ] {
        let item = registry.target(rule, target).unwrap();
        assert_eq!(
            item.safety,
            nospace_core::Safety::Caution,
            "{rule}/{target}"
        );
        assert!(!personal || item.personal, "{rule}/{target}");
    }
}

#[test]
fn builtin_rules_are_valid() {
    let registry = Registry::builtin().expect("built-in rules must load");
    assert!(registry.rules().len() >= 90);
}

fn rule_with(paths: &str, extra: &str) -> String {
    format!(
        r#"
id = "demo"
name = "Demo"
category = "app"

[[targets]]
id = "cache"
name = "Cache"
safety = "safe"
impact = "Rebuilds."
paths.all = [{paths}]
{extra}
"#
    )
}

#[test]
fn rejects_dangerous_patterns() {
    for pattern in [
        "/etc",
        "~",
        "~/*",
        "~/Documents",
        "~/Library/Caches",
        "~/a/../..",
        "~/a/**",
        "${PATH}/x",
    ] {
        let text = rule_with(&format!("\"{pattern}\""), "");
        assert!(parse_rule("demo.toml", &text).is_err(), "{pattern}");
    }
}

#[test]
fn accepts_scoped_patterns() {
    for pattern in [
        "~/.npm/_cacache",
        "~/Library/Caches/Foo",
        "${LOCALAPPDATA}/Foo/Cache",
    ] {
        let text = rule_with(&format!("\"{pattern}\""), "");
        assert!(parse_rule("demo.toml", &text).is_ok(), "{pattern}");
    }
}

#[test]
fn rejects_unknown_fields_and_bad_strategies() {
    assert!(parse_rule("demo.toml", &rule_with("\"~/.x\"", "colour = 1")).is_err());
    let keep_zero = r#"strategy = { kind = "keep-newest", keep = 0 }"#;
    assert!(parse_rule("demo.toml", &rule_with("\"~/.x/*\"", keep_zero)).is_err());
    for extra in [
        r#"exclude = ["~/.x/["]"#,
        r#"strategy = { kind = "large-files", min_size_mb = 100000000000000 }"#,
    ] {
        assert!(parse_rule("demo.toml", &rule_with("\"~/.x/*\"", extra)).is_err());
    }
    let reserved = rule_with("\"~/.x/*\"", "").replace("demo", "tracked-folders");
    assert!(parse_rule("demo.toml", &reserved).is_err());
}

#[test]
fn absolute_paths_only_for_report_targets() {
    let report = r#"strategy = { kind = "report" }"#;
    assert!(parse_rule("demo.toml", &rule_with("\"/Library/Audio\"", report)).is_ok());
    assert!(parse_rule("demo.toml", &rule_with("\"/Library/Audio\"", "")).is_err());
    assert!(parse_rule("demo.toml", &rule_with("\"/*\"", report)).is_err());
}

#[test]
fn only_temp_folders_may_be_emptied_whole() {
    assert!(parse_rule("demo.toml", &rule_with("\"${TMPDIR}/*\"", "")).is_ok());
    assert!(parse_rule("demo.toml", &rule_with("\"${LOCALAPPDATA}/*\"", "")).is_err());
    assert!(parse_rule("demo.toml", &rule_with("\"${APPLICATIONS}/*\"", "")).is_err());
}

#[test]
fn report_links_must_open_system_settings() {
    for (extra, ok) in [
        (
            r#"strategy = { kind = "report", action = "Open", link = "x-apple.systempreferences:com.apple.settings.Storage" }"#,
            true,
        ),
        (
            r#"strategy = { kind = "report", action = "Open", link = "https://example.com" }"#,
            false,
        ),
        (r#"strategy = { kind = "report", action = "Open" }"#, false),
    ] {
        assert_eq!(
            parse_rule("demo.toml", &rule_with("\"~/x\"", extra)).is_ok(),
            ok,
            "{extra}"
        );
    }
}

#[test]
fn unused_apps_need_a_real_waiting_period() {
    let strategy = r#"strategy = { kind = "unused-apps" }"#;
    let paths = "\"${APPLICATIONS}/*.app\"";
    assert!(parse_rule("demo.toml", &rule_with(paths, strategy)).is_err());
    let waited = format!("min_age_days = 90\n{strategy}");
    assert!(parse_rule("demo.toml", &rule_with(paths, &waited)).is_ok());
}
