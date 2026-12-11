//! Loads and validates rule files: the built-in set plus the user's own.

use crate::error::Error;
use crate::rule::{Rule, Strategy, Target};
use crate::safety::{validate_pattern, Scope};
use include_dir::{include_dir, Dir};
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

static BUILTIN: Dir<'static> = include_dir!("$CARGO_MANIFEST_DIR/../../rules");

#[derive(Debug, Clone, Default)]
pub struct Registry {
    rules: Vec<Rule>,
    /// User rule files that were skipped, with the reason.
    pub warnings: Vec<String>,
}

impl Registry {
    /// The rules compiled into the binary.
    pub fn builtin() -> Result<Registry, Error> {
        let mut sources = Vec::new();
        collect_builtin(&BUILTIN, &mut sources);
        Registry::from_sources(sources)
    }

    /// Built-in rules plus `*.toml` files from the user's rules folder
    /// (`<config dir>/nospace/rules`). A user rule replaces a built-in rule
    /// with the same id; an invalid user file is skipped with a warning.
    pub fn load() -> Result<Registry, Error> {
        let mut registry = Registry::builtin()?;
        if let Some(dir) = Registry::user_dir() {
            registry.add_user_dir(&dir);
        }
        Ok(registry)
    }

    pub fn user_dir() -> Option<PathBuf> {
        Some(config_dir()?.join("rules"))
    }

    /// Builds a registry from `(file name, TOML text)` pairs. Ids must be unique.
    pub fn from_sources(
        sources: impl IntoIterator<Item = (String, String)>,
    ) -> Result<Registry, Error> {
        let mut rules = BTreeMap::new();
        for (file, text) in sources {
            let rule = parse_rule(&file, &text)?;
            if let Some(previous) = rules.insert(rule.id.clone(), rule) {
                return Err(Error::Invalid {
                    file,
                    message: format!("duplicate rule id `{}`", previous.id),
                });
            }
        }
        Ok(Registry {
            rules: rules.into_values().collect(),
            warnings: Vec::new(),
        })
    }

    pub fn add_user_dir(&mut self, dir: &Path) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for path in entries.flatten().map(|entry| entry.path()) {
            if path.extension().is_none_or(|ext| ext != "toml") {
                continue;
            }
            let file = path.display().to_string();
            let parsed = fs::read_to_string(&path)
                .map_err(|e| format!("{file}: {e}"))
                .and_then(|text| parse_rule(&file, &text).map_err(|e| e.to_string()));
            match parsed {
                Ok(rule) => {
                    self.rules.retain(|existing| existing.id != rule.id);
                    self.rules.push(rule);
                }
                Err(warning) => self.warnings.push(warning),
            }
        }
        self.rules.sort_by(|a, b| a.id.cmp(&b.id));
    }

    pub fn rules(&self) -> &[Rule] {
        &self.rules
    }

    pub fn target(&self, rule_id: &str, target_id: &str) -> Option<&Target> {
        self.rules
            .iter()
            .find(|rule| rule.id == rule_id)?
            .targets
            .iter()
            .find(|target| target.id == target_id)
    }
}

fn collect_builtin(dir: &Dir<'_>, sources: &mut Vec<(String, String)>) {
    for file in dir.files() {
        if file.path().extension().is_some_and(|ext| ext == "toml") {
            let text = file.contents_utf8().unwrap_or_default().to_string();
            sources.push((file.path().display().to_string(), text));
        }
    }
    for sub in dir.dirs() {
        collect_builtin(sub, sources);
    }
}

/// Parses one rule file and checks it against the schema and safety guards.
pub fn parse_rule(file: &str, text: &str) -> Result<Rule, Error> {
    let rule: Rule = toml::from_str(text).map_err(|source| Error::Parse {
        file: file.to_string(),
        source: Box::new(source),
    })?;
    validate(&rule).map_err(|message| Error::Invalid {
        file: file.to_string(),
        message,
    })?;
    Ok(rule)
}

fn validate(rule: &Rule) -> Result<(), String> {
    check_id(&rule.id)?;
    if rule.name.trim().is_empty() {
        return Err("`name` is empty".into());
    }
    if rule.targets.is_empty() {
        return Err("needs at least one target".into());
    }
    let mut seen = HashSet::new();
    for target in &rule.targets {
        check_id(&target.id)?;
        let fail = |why: &str| Err(format!("target `{}` {why}", target.id));
        if !seen.insert(&target.id) {
            return fail("is defined twice");
        }
        if target.name.trim().is_empty() || target.impact.trim().is_empty() {
            return fail("needs a `name` and an `impact`");
        }
        if target.paths.iter_all().next().is_none() {
            return fail("has no paths");
        }
        let scope = match target.strategy {
            Strategy::Report { .. } => Scope::ReadOnly,
            ref strategy if strategy.is_guarded() => Scope::Search,
            _ => Scope::Remove,
        };
        for pattern in target.paths.iter_all() {
            validate_pattern(pattern, scope)?;
        }
        for pattern in &target.exclude {
            validate_pattern(pattern, Scope::Search)?;
        }
        match &target.strategy {
            Strategy::KeepNewest { keep: 0 } => return fail("must keep at least 1"),
            Strategy::LargeFiles { min_size_mb, .. } if *min_size_mb < 10 => {
                return fail("needs `min_size_mb` of at least 10")
            }
            Strategy::UnusedApps if target.min_age_days < 30 => {
                return fail("needs `min_age_days` of at least 30")
            }
            Strategy::Report { action, link } => {
                // The desktop app opens these links, so only System Settings panes.
                let trusted = |link: &str| {
                    link.starts_with("x-apple.systempreferences:") && !link.contains(' ')
                };
                match (action, link) {
                    (None, None) => {}
                    (Some(_), Some(link)) if trusted(link) => {}
                    _ => {
                        return fail("needs both `action` and a System Settings `link`, or neither")
                    }
                }
            }
            Strategy::ProjectArtifacts { artifacts, .. } => {
                let plain = |s: &str| !s.is_empty() && !s.contains("..") && !s.starts_with('/');
                if artifacts.is_empty()
                    || artifacts
                        .iter()
                        .any(|a| !plain(&a.marker) || !plain(&a.dir) || a.dir.contains('/'))
                {
                    return fail("has an invalid `artifacts` list");
                }
            }
            _ => {}
        }
    }
    Ok(())
}

fn check_id(id: &str) -> Result<(), String> {
    let valid = !id.is_empty()
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
    if valid {
        Ok(())
    } else {
        Err(format!(
            "id `{id}` must be lowercase letters, digits and `-`"
        ))
    }
}

/// Where user rules and front-end settings live.
pub fn config_dir() -> Option<PathBuf> {
    Some(dirs::config_dir()?.join("nospace"))
}
