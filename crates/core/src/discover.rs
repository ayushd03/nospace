//! Turns a target into the concrete paths it would remove on this machine.
//! Adding a new `Strategy` variant means adding one arm here and, if removal
//! is special, one in `clean`.

use crate::env::Env;
use crate::rule::{Artifact, Strategy, Target};
use rayon::prelude::*;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::SystemTime;

/// Folders a home-folder search never descends into.
const SKIP_DIRS: &[&str] = &["Library", "Applications", "node_modules"];

/// Folder extensions that are really single documents or apps (macOS packages).
const PACKAGE_EXTENSIONS: &[&str] = &[
    "app",
    "bundle",
    "framework",
    "photoslibrary",
    "musiclibrary",
    "tvlibrary",
    "xcodeproj",
];

pub fn discover(env: &Env, target: &Target) -> Vec<PathBuf> {
    let excluded: Vec<glob::Pattern> = target
        .exclude
        .iter()
        .filter_map(|pattern| glob::Pattern::new(&env.expand(pattern)?).ok())
        .collect();
    let owner = home_owner(env);
    let read_only = matches!(target.strategy, Strategy::Report { .. });
    let matches: Vec<PathBuf> = env
        .resolve(&target.paths.for_os(env.os))
        .into_iter()
        .filter(|path| !excluded.iter().any(|pattern| pattern.matches_path(path)))
        .filter(|path| read_only || path.starts_with(&env.home) || owned_by(path, owner))
        .collect();
    // Recent items are labelled by `scan` instead of hidden here.
    let min_age = if target.show_recent {
        0
    } else {
        target.min_age_days
    };
    match &target.strategy {
        Strategy::Report { .. } => matches,
        Strategy::UnusedApps => crate::apps::unused(matches, min_age),
        Strategy::AppLeftovers => crate::apps::leftovers(
            matches
                .into_iter()
                .filter(|path| old_enough(path, min_age))
                .collect(),
            &env.home,
        ),
        Strategy::Remove => matches
            .into_iter()
            .filter(|path| old_enough(path, min_age))
            .collect(),
        // `git status` is the slow part, so worktrees are checked in parallel.
        Strategy::GitWorktrees => matches
            .into_par_iter()
            .filter(|path| old_enough(path, min_age) && is_clean_worktree(path))
            .collect(),
        Strategy::KeepNewest { keep } => {
            let mut dated: Vec<(SystemTime, PathBuf)> = matches
                .into_iter()
                .filter_map(|path| Some((modified(&path)?, path)))
                .collect();
            dated.sort_by_key(|(time, _)| std::cmp::Reverse(*time));
            dated
                .into_iter()
                .skip(*keep)
                .map(|(_, path)| path)
                .filter(|path| old_enough(path, min_age))
                .collect()
        }
        Strategy::ProjectArtifacts {
            artifacts,
            max_depth,
        } => dedup(
            matches
                .par_iter()
                .flat_map_iter(|root| find_artifacts(root, *max_depth, artifacts, min_age))
                .collect(),
        ),
        Strategy::LargeFiles {
            min_size_mb,
            max_depth,
        } => {
            let min_size = min_size_mb * 1_000_000;
            dedup(
                matches
                    .par_iter()
                    .flat_map_iter(|root| find_large_files(root, *max_depth, min_size, min_age))
                    .collect(),
            )
        }
    }
}

/// Outside the home folder (shared temp, Applications) only the user's own
/// files are offered: anything else could not be removed without a password.
#[cfg(unix)]
fn owned_by(path: &Path, owner: Option<u32>) -> bool {
    fs::symlink_metadata(path).is_ok_and(|meta| metadata_owned_by(&meta, owner))
}

#[cfg(not(unix))]
fn owned_by(_path: &Path, _owner: Option<u32>) -> bool {
    true
}

#[cfg(unix)]
pub(crate) fn home_owner(env: &Env) -> Option<u32> {
    use std::os::unix::fs::MetadataExt;
    fs::metadata(&env.home).ok().map(|meta| meta.uid())
}

#[cfg(not(unix))]
pub(crate) fn home_owner(_env: &Env) -> Option<u32> {
    None
}

#[cfg(unix)]
pub(crate) fn metadata_owned_by(meta: &fs::Metadata, owner: Option<u32>) -> bool {
    use std::os::unix::fs::MetadataExt;
    owner == Some(meta.uid())
}

#[cfg(not(unix))]
pub(crate) fn metadata_owned_by(_meta: &fs::Metadata, _owner: Option<u32>) -> bool {
    true
}

/// Overlapping search roots can report the same path twice.
fn dedup(mut paths: Vec<PathBuf>) -> Vec<PathBuf> {
    paths.sort();
    paths.dedup();
    paths
}

fn modified(path: &Path) -> Option<SystemTime> {
    fs::symlink_metadata(path).ok()?.modified().ok()
}

/// When `path` was last worked on: the newest change to it or to anything
/// directly inside it. Deeper changes are missed, which is fine for a hint.
pub(crate) fn last_used(path: &Path) -> Option<SystemTime> {
    let own = modified(path);
    if !fs::symlink_metadata(path).is_ok_and(|meta| meta.is_dir()) {
        return own;
    }
    let Ok(entries) = fs::read_dir(path) else {
        return own;
    };
    entries
        .flatten()
        .filter_map(|entry| entry.metadata().ok()?.modified().ok())
        .chain(own)
        .max()
}

pub(crate) fn item_last_used(
    target: &Target,
    path: &Path,
    usage: &crate::size::Usage,
) -> Option<SystemTime> {
    if usage.incomplete && target.show_recent {
        return None;
    }
    if matches!(target.strategy, Strategy::ProjectArtifacts { .. }) {
        return usage.newest.max(path.parent().and_then(last_used));
    }
    usage.newest
}

pub(crate) fn is_recent(target: &Target, used: Option<SystemTime>) -> bool {
    target.show_recent && !aged(used, target.min_age_days)
}

fn old_enough(path: &Path, min_age_days: u32) -> bool {
    min_age_days == 0 || aged(modified(path), min_age_days)
}

pub(crate) fn aged(modified: Option<SystemTime>, min_age_days: u32) -> bool {
    modified
        .and_then(|time| time.elapsed().ok())
        .is_some_and(|age| age.as_secs() >= u64::from(min_age_days) * 86_400)
}

fn git(dir: &Path, args: &[&str]) -> Option<Vec<u8>> {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .ok()?;
    out.status.success().then_some(out.stdout)
}

/// A linked worktree has a `.git` file (not folder). It is clean when
/// `git status` reports no modified or untracked files.
fn is_clean_worktree(path: &Path) -> bool {
    path.join(".git").is_file()
        && git(path, &["status", "--porcelain", "--untracked-files=normal"])
            .is_some_and(|out| out.is_empty())
}

fn untracked_artifacts(project: &Path, mut names: Vec<String>) -> Vec<String> {
    names.retain(|name| matches!(project.join(name).join(".git").try_exists(), Ok(false)));
    if names.is_empty()
        || project
            .ancestors()
            .all(|dir| matches!(dir.join(".git").try_exists(), Ok(false)))
    {
        return names;
    }
    let mut args = vec!["--literal-pathspecs", "ls-files", "-z", "--"];
    args.extend(names.iter().map(String::as_str));
    let Some(files) = git(project, &args) else {
        return Vec::new();
    };
    let tracked: std::collections::HashSet<_> = files
        .split(|byte| *byte == 0)
        .filter_map(|file| file.split(|byte| *byte == b'/').next())
        .collect();
    names.retain(|name| !tracked.contains(name.as_bytes()));
    names
}

/// Sub-folders worth descending into during a home-folder search.
fn is_searchable(name: &str) -> bool {
    let is_package = Path::new(name)
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| PACKAGE_EXTENSIONS.contains(&ext));
    !name.starts_with('.') && !SKIP_DIRS.contains(&name) && !is_package
}

/// Home-folder searches visit every folder, so sub-folders are searched in
/// parallel and a file is only inspected when the answer depends on it.
fn find_artifacts(
    dir: &Path,
    depth_left: usize,
    artifacts: &[Artifact],
    min_age_days: u32,
) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut hits = Vec::new();
    let mut siblings = Vec::new();
    let mut subdirs = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let is_dir = entry.file_type().is_ok_and(|kind| kind.is_dir());
        if is_dir && artifacts.iter().any(|a| a.dir == name) {
            // Several entries may share a folder name with different markers.
            let proven = artifacts
                .iter()
                .any(|a| a.dir == name && dir.join(&a.marker).exists());
            if proven {
                hits.push(name);
                continue;
            }
        }
        if is_dir && is_searchable(&name) {
            subdirs.push(entry.path());
        }
        if min_age_days > 0 {
            siblings.push(entry);
        }
    }
    let mut found = Vec::new();
    // Any recently touched sibling means the project is in use. Only worth
    // checking where there is something to report.
    let stale = || {
        siblings
            .iter()
            .all(|entry| old_enough(&entry.path(), min_age_days))
    };
    if !hits.is_empty() && stale() {
        found.extend(
            untracked_artifacts(dir, hits)
                .into_iter()
                .map(|name| dir.join(name)),
        );
    }
    if depth_left > 0 {
        found.par_extend(subdirs.par_iter().flat_map_iter(|subdir| {
            find_artifacts(subdir, depth_left - 1, artifacts, min_age_days)
        }));
    }
    found
}

fn find_large_files(
    dir: &Path,
    depth_left: usize,
    min_size: u64,
    min_age_days: u32,
) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    let mut subdirs = Vec::new();
    for entry in entries.flatten() {
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_file() {
            let Ok(meta) = entry.metadata() else { continue };
            let old = min_age_days == 0 || aged(meta.modified().ok(), min_age_days);
            if meta.len() >= min_size && old {
                found.push(entry.path());
            }
        } else if kind.is_dir()
            && depth_left > 0
            && is_searchable(&entry.file_name().to_string_lossy())
        {
            subdirs.push(entry.path());
        }
    }
    found.par_extend(
        subdirs.par_iter().flat_map_iter(|subdir| {
            find_large_files(subdir, depth_left - 1, min_size, min_age_days)
        }),
    );
    found
}
