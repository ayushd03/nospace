use crate::advice::{self, Advice, MIN_ADVICE_SIZE};
use crate::choices::Choices;
use crate::clean::{Outcome, Selection};
use crate::discover::{discover, is_recent, item_last_used};
use crate::env::Env;
use crate::registry::Registry;
use crate::rule::{Category, Rule, Safety, Strategy, Target};
use crate::safety::{PathGuard, ProtectedPaths};
use crate::size::usage_of;
use rayon::prelude::*;
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::time::UNIX_EPOCH;

#[derive(Debug, Clone, Serialize)]
pub struct Item {
    pub path: PathBuf,
    pub size: u64,
    /// The target's safety, unless the user chose to always clean this item.
    /// Recent items are always `Caution`.
    pub safety: Safety,
    /// When it was last worked on, in Unix milliseconds. For a build folder,
    /// when its project was.
    pub modified: Option<u64>,
    /// Newer than the target's `min_age_days`: shown, but never preselected,
    /// promoted by an "always clean" choice, or cleaned unattended.
    pub recent: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct TargetReport {
    pub id: String,
    pub name: String,
    pub safety: Safety,
    pub impact: String,
    pub size: u64,
    pub items: Vec<Item>,
    /// Yields to every other target where the two overlap.
    #[serde(skip)]
    pub fallback: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct RuleReport {
    pub id: String,
    pub name: String,
    pub category: Category,
    pub size: u64,
    pub targets: Vec<TargetReport>,
}

/// Everything found, largest first. Rules with nothing to remove are omitted.
#[derive(Debug, Clone, Serialize)]
pub struct Report {
    pub size: u64,
    pub rules: Vec<RuleReport>,
    /// Space only the user can reclaim, such as a pending system update.
    pub advice: Vec<Advice>,
}

impl Report {
    /// Items at one safety level, with the target that reported them.
    fn items(&self, safety: Safety) -> impl Iterator<Item = (&RuleReport, &TargetReport, &Item)> {
        self.rules.iter().flat_map(move |rule| {
            rule.targets.iter().flat_map(move |target| {
                target
                    .items
                    .iter()
                    .filter(move |item| item.safety == safety)
                    .map(move |item| (rule, target, item))
            })
        })
    }

    /// Bytes found at one safety level.
    pub fn size_of(&self, safety: Safety) -> u64 {
        self.items(safety).map(|(_, _, item)| item.size).sum()
    }

    /// Everything found at one safety level, ready to pass to `clean`. This
    /// is how a front end cleans without asking the user to pick items, so
    /// recent items are left out: only a user picking them one by one removes them.
    pub fn selections(&self, safety: Safety) -> Vec<Selection> {
        let mut selections: Vec<Selection> = Vec::new();
        for (rule, target, item) in self.items(safety).filter(|(_, _, item)| !item.recent) {
            match selections.last_mut() {
                Some(last) if last.rule_id == rule.id && last.target_id == target.id => {
                    last.paths.push(item.path.clone())
                }
                _ => selections.push(Selection {
                    rule_id: rule.id.clone(),
                    target_id: target.id.clone(),
                    paths: vec![item.path.clone()],
                }),
            }
        }
        selections
    }

    /// Bytes occupied by permanently deleted paths according to this report.
    /// Shared blocks and snapshots can make the actual gain smaller.
    pub fn freed(&self, outcomes: &[Outcome]) -> u64 {
        let sizes: HashMap<&PathBuf, u64> = self
            .rules
            .iter()
            .flat_map(|rule| &rule.targets)
            .flat_map(|target| &target.items)
            .map(|item| (&item.path, item.size))
            .collect();
        outcomes
            .iter()
            .filter(|outcome| outcome.error.is_none() && !outcome.trashed)
            .filter_map(|outcome| sizes.get(&outcome.path))
            .sum()
    }

    /// Applies the user's standing choices: hides what they never want
    /// cleaned and moves what they always want cleaned into the safe lane.
    pub fn apply(&mut self, choices: &Choices) {
        let mut protected = ProtectedPaths::default();
        for path in choices.never_paths() {
            protected.insert(path.to_path_buf());
        }
        for rule in &self.rules {
            for target in &rule.targets {
                if choices
                    .never
                    .contains_key(&format!("{}/{}", rule.id, target.id))
                {
                    for item in &target.items {
                        protected.insert(item.path.clone());
                    }
                }
            }
        }
        for rule in &mut self.rules {
            for target in &mut rule.targets {
                let row = format!("{}/{}", rule.id, target.id);
                target.items.retain(|item| {
                    !choices.never_cleans(&row, &item.path) && !protected.overlaps(&item.path)
                });
                for item in &mut target.items {
                    if !item.recent && choices.always_cleans(&row, &item.path) {
                        item.safety = Safety::Safe;
                    }
                }
            }
        }
        self.tidy();
    }

    /// Drops empty targets and rules, and recomputes sizes and order.
    fn tidy(&mut self) {
        for rule in &mut self.rules {
            for target in &mut rule.targets {
                target.size = target.items.iter().map(|item| item.size).sum();
            }
            rule.targets.retain(|target| !target.items.is_empty());
            rule.targets
                .sort_by_key(|target| std::cmp::Reverse(target.size));
            rule.size = rule.targets.iter().map(|target| target.size).sum();
        }
        self.rules.retain(|rule| !rule.targets.is_empty());
        self.rules.sort_by_key(|rule| std::cmp::Reverse(rule.size));
        self.size = self.rules.iter().map(|rule| rule.size).sum();
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Progress {
    pub done: usize,
    pub total: usize,
    /// Name of the rule that just finished.
    pub rule: String,
    /// Bytes found so far.
    pub found: u64,
}

/// Targets smaller than this are not worth a row in the report.
const MIN_TARGET_SIZE: u64 = 1_000_000;

/// What scanning one target produced.
enum Found {
    Items(TargetReport),
    Advice(Advice),
    /// Skipped: macOS will not show it without Full Disk Access.
    Locked,
    Nothing,
}

/// Read-only: measures what each rule would remove. Never deletes.
pub fn scan(registry: &Registry, env: &Env, on_progress: &(dyn Fn(Progress) + Sync)) -> Report {
    let guard = registry.cleanup_guard(env);
    let total = registry.rules().len();
    let done = AtomicUsize::new(0);
    let found = AtomicU64::new(0);
    let per_rule: Vec<(Option<RuleReport>, Vec<Advice>, bool)> = registry
        .rules()
        .par_iter()
        .map(|rule| {
            let results: Vec<Found> = rule
                .targets
                .par_iter()
                .map(|target| scan_target(env, rule, target, &guard))
                .collect();
            let mut targets = Vec::new();
            let mut advice = Vec::new();
            let mut locked = false;
            for result in results {
                match result {
                    Found::Items(report) => targets.push(report),
                    Found::Advice(entry) => advice.push(entry),
                    Found::Locked => locked = true,
                    Found::Nothing => {}
                }
            }
            let size: u64 = targets.iter().map(|target| target.size).sum();
            on_progress(Progress {
                done: done.fetch_add(1, Ordering::Relaxed) + 1,
                total,
                rule: rule.name.clone(),
                found: found.fetch_add(size, Ordering::Relaxed) + size,
            });
            let report = (!targets.is_empty()).then(|| RuleReport {
                id: rule.id.clone(),
                name: rule.name.clone(),
                category: rule.category,
                size,
                targets,
            });
            (report, advice, locked)
        })
        .collect();

    let mut rules = Vec::new();
    let mut reported = Vec::new();
    let mut locked = Vec::new();
    for ((report, advice, is_locked), rule) in per_rule.into_iter().zip(registry.rules()) {
        rules.extend(report);
        reported.extend(advice);
        if is_locked {
            locked.push(rule.name.clone());
        }
    }
    resolve_overlaps(&mut rules);
    reported.sort_by_key(|entry| std::cmp::Reverse(entry.size));

    let mut advice: Vec<Advice> = advice::full_disk_access(&locked).into_iter().collect();
    advice.extend(reported);
    advice.extend(advice::system(env));
    let mut report = Report {
        size: 0,
        rules,
        advice,
    };
    report.tidy();
    report
}

/// Makes sure no space is offered twice. Fallback items give way to any item
/// they overlap; then exact duplicates keep their first report; then items
/// inside another reported item are dropped (a build folder inside a
/// worktree that is itself listed).
fn resolve_overlaps(rules: &mut [RuleReport]) {
    let specific: HashSet<PathBuf> = items(rules)
        .filter(|(target, _)| !target.fallback)
        .map(|(_, item)| item.path.clone())
        .collect();
    let above_specific: HashSet<&Path> = specific
        .iter()
        .flat_map(|path| path.ancestors().skip(1))
        .collect();
    let overlaps = |path: &Path| {
        specific.contains(path)
            || above_specific.contains(path)
            || path.ancestors().skip(1).any(|dir| specific.contains(dir))
    };
    let mut seen = HashSet::new();
    for rule in rules.iter_mut() {
        for target in &mut rule.targets {
            let fallback = target.fallback;
            target.items.retain(|item| {
                (!fallback || !overlaps(&item.path)) && seen.insert(item.path.clone())
            });
        }
    }

    let all: HashSet<PathBuf> = items(rules).map(|(_, item)| item.path.clone()).collect();
    for rule in rules.iter_mut() {
        for target in &mut rule.targets {
            target
                .items
                .retain(|item| !item.path.ancestors().skip(1).any(|dir| all.contains(dir)));
        }
    }
}

fn items(rules: &[RuleReport]) -> impl Iterator<Item = (&TargetReport, &Item)> {
    rules
        .iter()
        .flat_map(|rule| &rule.targets)
        .flat_map(|target| target.items.iter().map(move |item| (target, item)))
}

fn scan_target(env: &Env, rule: &Rule, target: &Target, guard: &PathGuard<'_>) -> Found {
    if target.needs_full_disk_access && !env.full_disk_access {
        return Found::Locked;
    }
    let read_only = matches!(target.strategy, Strategy::Report { .. });
    let mut items: Vec<Item> = discover(env, target)
        .into_par_iter()
        .filter(|path| read_only || guard.check_path(path).is_ok())
        .map(|path| {
            let usage = usage_of(&path);
            let used = item_last_used(target, &path, &usage);
            let recent = is_recent(target, used);
            Item {
                size: usage.bytes,
                path,
                safety: if recent {
                    Safety::Caution
                } else {
                    target.safety
                },
                modified: used
                    .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
                    .map(|age| age.as_millis() as u64),
                recent,
            }
        })
        .filter(|item| item.size > 0)
        .collect();
    let size: u64 = items.iter().map(|item| item.size).sum();
    if let Strategy::Report { .. } = target.strategy {
        return if size >= MIN_ADVICE_SIZE {
            Found::Advice(advice::from_target(rule, target, size))
        } else {
            Found::Nothing
        };
    }
    if size < MIN_TARGET_SIZE {
        return Found::Nothing;
    }
    items.sort_by_key(|entry| std::cmp::Reverse(entry.size));
    Found::Items(TargetReport {
        id: target.id.clone(),
        name: target.name.clone(),
        safety: target.safety,
        impact: target.impact.clone(),
        size,
        items,
        fallback: target.fallback,
    })
}
