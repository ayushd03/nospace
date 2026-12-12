//! The disk map: how much each folder holds, for the user to explore.
//! Read-only; removal goes through `clean::trash`.

use crate::env::{Env, Os};
use crate::safety::plain_absolute;
use crate::size::Sizing;
use crate::Registry;
use rayon::prelude::*;
use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub path: PathBuf,
    pub size: u64,
    pub is_dir: bool,
    /// The entry's modification time in Unix milliseconds.
    pub modified: Option<u64>,
    /// `clean::trash` would accept it.
    pub deletable: bool,
    /// A folder inside the home folder, which the user can track.
    pub trackable: bool,
}

#[derive(Debug, Serialize)]
pub struct Breakdown {
    pub entries: Vec<Entry>,
    /// Some paths could not be read, so the measured total is incomplete.
    pub incomplete: bool,
}

/// The top of the map: the folders that hold everything apps can see on the
/// disk with the home folder. What they do not add up to is the system.
/// The folder holding home is split up, so home is its own entry at the top.
pub fn roots(env: &Env) -> Vec<PathBuf> {
    let mut roots = split_home_root(&env.home, top_folders(env));
    if !roots.iter().any(|root| env.home.starts_with(root)) {
        roots.push(env.home.clone());
    }
    roots
}

fn split_home_root(home: &Path, roots: Vec<PathBuf>) -> Vec<PathBuf> {
    let homes = home.parent();
    roots
        .into_iter()
        .flat_map(|root| match homes {
            Some(homes) if root == homes => fs::read_dir(&root)
                .map(|entries| entries.flatten().map(|entry| entry.path()).collect())
                .unwrap_or_else(|_| vec![home.to_path_buf()]),
            _ => vec![root],
        })
        .collect()
}

fn top_folders(env: &Env) -> Vec<PathBuf> {
    match env.os {
        // The Data volume's firmlinks. /Volumes is left out: it holds other disks.
        Os::Macos => [
            "/Applications",
            "/Library",
            "/Users",
            "/opt",
            "/private",
            "/usr/local",
            "/cores",
        ]
        .iter()
        .map(PathBuf::from)
        .filter(|path| path.is_dir())
        .collect(),
        Os::Linux => same_device_children(&env.home),
        Os::Windows => vec![env.home.clone()],
    }
}

/// Folders at the top of `/` on the same device as `home`.
#[cfg(unix)]
fn same_device_children(home: &Path) -> Vec<PathBuf> {
    use std::os::unix::fs::MetadataExt;
    let Ok(dev) = fs::metadata(home).map(|meta| meta.dev()) else {
        return vec![home.to_path_buf()];
    };
    fs::read_dir("/")
        .map(|entries| {
            entries
                .flatten()
                .filter(|entry| {
                    // `DirEntry::metadata` does not follow symlinks.
                    entry
                        .metadata()
                        .is_ok_and(|meta| meta.is_dir() && meta.dev() == dev)
                })
                .map(|entry| entry.path())
                .collect()
        })
        .unwrap_or_default()
}

#[cfg(not(unix))]
fn same_device_children(home: &Path) -> Vec<PathBuf> {
    vec![home.to_path_buf()]
}

/// Measures direct children of the given folder, or the top of the home
/// volume. The result is sorted once and can be sent in one message.
pub fn breakdown(registry: &Registry, env: &Env, dir: Option<&Path>) -> Result<Breakdown, String> {
    breakdown_with_progress(registry, env, dir, &|_| {})
}

pub fn breakdown_with_progress(
    registry: &Registry,
    env: &Env,
    dir: Option<&Path>,
    on_root: &(dyn Fn(&Entry) + Sync),
) -> Result<Breakdown, String> {
    let home = fs::metadata(&env.home).map_err(|e| format!("cannot inspect home volume: {e}"))?;
    let sizing = Sizing::new(&home);
    let mut incomplete = false;
    let paths: Vec<PathBuf> = match dir {
        Some(dir) => {
            plain_absolute(dir)?;
            let meta =
                fs::symlink_metadata(dir).map_err(|e| format!("cannot inspect folder: {e}"))?;
            if !meta.is_dir() || !sizing.includes(&meta) {
                return Err("the path is not a folder on your home volume".into());
            }
            fs::read_dir(dir)
                .map_err(|e| format!("cannot read folder: {e}"))?
                .filter_map(|entry| match entry {
                    Ok(entry) => Some(entry.path()),
                    Err(_) => {
                        incomplete = true;
                        None
                    }
                })
                .collect()
        }
        None => roots(env),
    };
    let guard = registry.cleanup_guard(env);
    let track_guard = (!registry.choices().never.is_empty()).then(|| registry.read_only_guard(env));
    let parent = dir.and_then(|dir| dir.canonicalize().ok());
    let progressive = dir.is_none() && paths.len() <= 100;
    let (mut entries, unreadable): (Vec<_>, usize) = paths
        .into_par_iter()
        .fold(
            || (Vec::new(), 0),
            |(mut entries, mut unreadable), path| {
                let Ok(meta) = fs::symlink_metadata(&path) else {
                    return (entries, unreadable + 1);
                };
                if !sizing.includes(&meta) {
                    return (entries, unreadable);
                }
                let usage = sizing.measure(&path, &meta);
                unreadable += usize::from(usage.incomplete);
                let real = parent
                    .as_ref()
                    .zip(path.file_name())
                    .map(|(parent, name)| parent.join(name));
                let eligibility = |guard: &crate::safety::PathGuard<'_>| match &real {
                    Some(real) => guard.map_eligibility_resolved(&path, real, &meta),
                    None => guard.map_eligibility(&path, &meta),
                };
                let (deletable, trackable) = eligibility(&guard);
                let entry = Entry {
                    size: usage.bytes,
                    is_dir: meta.is_dir(),
                    modified: meta
                        .modified()
                        .ok()
                        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
                        .map(|age| age.as_millis() as u64),
                    deletable,
                    trackable: trackable
                        || (meta.is_dir()
                            && track_guard
                                .as_ref()
                                .is_some_and(|guard| eligibility(guard).1)),
                    path,
                };
                if progressive {
                    on_root(&entry);
                }
                entries.push(entry);
                (entries, unreadable)
            },
        )
        .reduce(
            || (Vec::new(), 0),
            |(mut entries, unreadable), (mut more, another)| {
                entries.append(&mut more);
                (entries, unreadable + another)
            },
        );
    entries.sort_unstable_by(|a, b| b.size.cmp(&a.size).then_with(|| a.path.cmp(&b.path)));
    Ok(Breakdown {
        entries,
        incomplete: incomplete || unreadable > 0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn home_is_listed_separately_from_its_siblings() {
        let fixtures = tempfile::tempdir().unwrap();
        let homes = fixtures.path().join("homes");
        let home = homes.join("mine");
        let another = homes.join("another");
        fs::create_dir_all(&home).unwrap();
        fs::create_dir(&another).unwrap();
        let mut roots = split_home_root(&home, vec![homes]);
        roots.sort();
        assert_eq!(roots, [another, home]);
    }
}
