use crate::discover::{discover, is_recent, item_last_used};
use crate::env::Env;
use crate::registry::Registry;
use crate::rule::{Safety, Strategy, Target};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use walkdir::WalkDir;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Mode {
    /// Remove permanently where the target allows it.
    Delete,
    /// Move to the system trash. Space is freed when the trash is emptied.
    Trash,
}

/// Paths the user approved, tied to the target that reported them.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Selection {
    pub rule_id: String,
    pub target_id: String,
    pub paths: Vec<PathBuf>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Outcome {
    pub path: PathBuf,
    /// `None` when the path was removed.
    pub error: Option<String>,
    /// Moved to the trash rather than deleted, so its space is not free yet.
    pub trashed: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct CleanProgress {
    pub done: usize,
    pub total: usize,
    /// Bytes are not known here; front ends map paths back to scan sizes.
    pub path: PathBuf,
    pub removed: bool,
}

/// Removes the selected paths.
///
/// A path is only touched if its target still reports it and it passes the
/// safety guard, so a caller (including a compromised UI) cannot use this to
/// delete arbitrary files. Everything runs in parallel except worktrees of
/// one target, because git cannot remove two worktrees of the same repository
/// at once.
pub fn clean(
    registry: &Registry,
    env: &Env,
    selections: &[Selection],
    mode: Mode,
    on_progress: &(dyn Fn(CleanProgress) + Sync),
) -> Vec<Outcome> {
    clean_selected(
        registry,
        env,
        selections,
        mode,
        Approval::Individual,
        on_progress,
    )
}

/// Removes reviewed items. Active items must still be individually approved.
pub fn clean_reviewed(
    registry: &Registry,
    env: &Env,
    selections: &[Selection],
    active_paths: &HashSet<PathBuf>,
    mode: Mode,
    on_progress: &(dyn Fn(CleanProgress) + Sync),
) -> Vec<Outcome> {
    clean_selected(
        registry,
        env,
        selections,
        mode,
        Approval::Reviewed(active_paths),
        on_progress,
    )
}

/// Cleans a batch without item-by-item approval. Rechecks recency and the
/// current safety level as close to removal as possible.
pub fn clean_bulk(
    registry: &Registry,
    env: &Env,
    selections: &[Selection],
    mode: Mode,
    max_safety: Safety,
    on_progress: &(dyn Fn(CleanProgress) + Sync),
) -> Vec<Outcome> {
    clean_selected(
        registry,
        env,
        selections,
        mode,
        Approval::Bulk(max_safety),
        on_progress,
    )
}

enum Approval<'a> {
    Individual,
    Reviewed(&'a HashSet<PathBuf>),
    Bulk(Safety),
}

fn clean_selected(
    registry: &Registry,
    env: &Env,
    selections: &[Selection],
    mode: Mode,
    approval: Approval<'_>,
    on_progress: &(dyn Fn(CleanProgress) + Sync),
) -> Vec<Outcome> {
    let guard = registry.cleanup_guard(env);
    let total = selections
        .iter()
        .map(|selection| selection.paths.len())
        .sum();
    let done = AtomicUsize::new(0);
    selections
        .par_iter()
        .flat_map(|selection| {
            let target = registry.target(&selection.rule_id, &selection.target_id);
            let row = format!("{}/{}", selection.rule_id, selection.target_id);
            let allowed: HashSet<PathBuf> = target
                .filter(|target| !target.needs_full_disk_access || env.full_disk_access)
                .map(|target| discover(env, target).into_iter().collect())
                .unwrap_or_default();
            let remove_one = |path: &PathBuf| {
                let result = match target {
                    None => Err("unknown rule or target".to_string()),
                    Some(target) if matches!(target.strategy, Strategy::Report { .. }) => {
                        Err("only its own app can remove this".to_string())
                    }
                    Some(_) if !allowed.contains(path) => {
                        Err("no longer matches its rule; scan again".to_string())
                    }
                    Some(_) if registry.choices().never_cleans(&row, path) => {
                        Err("marked Never clean".to_string())
                    }
                    Some(target) => guard.check_path(path).and_then(|()| {
                        let allows_active = match approval {
                            Approval::Individual => true,
                            Approval::Reviewed(paths) => paths.contains(path),
                            Approval::Bulk(_) => false,
                        };
                        if !allows_active
                            && target.show_recent
                            && is_recent(
                                target,
                                item_last_used(target, path, &crate::size::usage_of(path)),
                            )
                        {
                            return Err(
                                "recently active; select it individually to clean it".into()
                            );
                        }
                        if matches!(approval, Approval::Bulk(Safety::Safe))
                            && target.safety != Safety::Safe
                            && !registry.choices().always_cleans(&row, path)
                        {
                            return Err("needs individual review".into());
                        }
                        remove(env, path, target, mode)
                    }),
                };
                on_progress(CleanProgress {
                    done: done.fetch_add(1, Ordering::Relaxed) + 1,
                    total,
                    path: path.clone(),
                    removed: result.is_ok(),
                });
                Outcome {
                    path: path.clone(),
                    trashed: result == Ok(Removal::Trashed),
                    error: result.err(),
                }
            };
            let one_at_a_time =
                target.is_some_and(|target| matches!(target.strategy, Strategy::GitWorktrees));
            let outcomes: Vec<Outcome> = if one_at_a_time {
                selection.paths.iter().map(remove_one).collect()
            } else {
                selection.paths.par_iter().map(remove_one).collect()
            };
            outcomes
        })
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Removal {
    Deleted,
    Trashed,
}

/// How a path is removed. Git decides for worktrees; the user's own files
/// stay recoverable; what is already in the trash is deleted, since moving it
/// there again would free nothing.
fn removal(target: &Target, in_trash: bool, mode: Mode) -> Option<Removal> {
    let personal = target.personal || matches!(target.strategy, Strategy::LargeFiles { .. });
    match (&target.strategy, mode) {
        (Strategy::GitWorktrees, _) => None,
        _ if personal => Some(Removal::Trashed),
        _ if in_trash => Some(Removal::Deleted),
        (_, Mode::Trash) => Some(Removal::Trashed),
        (_, Mode::Delete) => Some(Removal::Deleted),
    }
}

fn remove(env: &Env, path: &Path, target: &Target, mode: Mode) -> Result<Removal, String> {
    let in_trash = [".Trash", ".local/share/Trash"]
        .iter()
        .any(|trash| path.starts_with(env.home.join(trash)));
    match removal(target, in_trash, mode) {
        None => remove_worktree(path).map(|()| Removal::Deleted),
        Some(Removal::Trashed) => move_to_trash(path).map(|()| Removal::Trashed),
        Some(Removal::Deleted) => delete(path)
            .map(|()| Removal::Deleted)
            .map_err(|e| e.to_string()),
    }
}

/// Lets git remove the worktree. Without `--force` git refuses when there are
/// uncommitted changes, which is the behavior we want.
fn remove_worktree(path: &Path) -> Result<(), String> {
    let git = |args: &[&str]| {
        Command::new("git")
            .arg("-C")
            .arg(path)
            .args(args)
            .output()
            .map_err(|e| format!("could not run git: {e}"))
    };
    let common = git(&["rev-parse", "--path-format=absolute", "--git-common-dir"])?;
    let common = String::from_utf8_lossy(&common.stdout).trim().to_string();
    if common.is_empty() {
        return Err("not a git worktree".into());
    }
    let out = Command::new("git")
        .arg("--git-dir")
        .arg(&common)
        .args(["worktree", "remove"])
        .arg(path)
        .output()
        .map_err(|e| format!("could not run git: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

/// Moves one eligible path the user picked in the disk map to the trash.
pub fn trash(registry: &Registry, env: &Env, path: &Path) -> Result<(), String> {
    let meta = fs::symlink_metadata(path).map_err(|e| format!("cannot inspect path: {e}"))?;
    if !registry.cleanup_guard(env).map_eligibility(path, &meta).0 {
        return Err("this location cannot be moved to the Trash from the disk map".into());
    }
    move_to_trash(path)
}

fn move_to_trash(path: &Path) -> Result<(), String> {
    #[allow(unused_mut)]
    let mut context = trash::TrashContext::default();
    #[cfg(target_os = "macos")]
    {
        // The default asks Finder, which needs an automation permission prompt.
        use trash::macos::{DeleteMethod, TrashContextExtMacos};
        context.set_delete_method(DeleteMethod::NsFileManager);
    }
    context.delete(path).map_err(|e| e.to_string())
}

fn delete(path: &Path) -> io::Result<()> {
    if !fs::symlink_metadata(path)?.is_dir() {
        return fs::remove_file(path);
    }
    match remove_tree(path).or_else(|_| fs::remove_dir_all(path)) {
        // Some caches (Go modules) are stored read-only.
        Err(e) if e.kind() == io::ErrorKind::PermissionDenied => {
            make_writable(path);
            fs::remove_dir_all(path)
        }
        result => result,
    }
}

/// `remove_dir_all`, with sub-folders removed in parallel. Large caches hold
/// hundreds of thousands of files, and unlinking them one by one is what makes
/// cleaning slow. Symlinks are removed, never followed.
fn remove_tree(dir: &Path) -> io::Result<()> {
    let entries: Vec<fs::DirEntry> = fs::read_dir(dir)?.collect::<io::Result<_>>()?;
    entries.par_iter().try_for_each(|entry| {
        if entry.file_type()?.is_dir() {
            remove_tree(&entry.path())
        } else {
            fs::remove_file(entry.path())
        }
    })?;
    fs::remove_dir(dir)
}

fn make_writable(path: &Path) {
    for entry in WalkDir::new(path).follow_links(false).into_iter().flatten() {
        let Ok(meta) = entry.metadata() else { continue };
        if meta.file_type().is_symlink() {
            continue;
        }
        let mut perms = meta.permissions();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            perms.set_mode(perms.mode() | 0o700);
        }
        #[cfg(not(unix))]
        perms.set_readonly(false);
        let _ = fs::set_permissions(entry.path(), perms);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry::parse_rule;

    fn target(extra: &str) -> Target {
        let text = format!(
            "id = \"t\"\nname = \"T\"\ncategory = \"app\"\n[[targets]]\nid = \"t\"\nname = \"T\"\nimpact = \"I.\"\npaths.all = [\"~/.t/*\"]\n{extra}"
        );
        parse_rule("t.toml", &text).unwrap().targets.remove(0)
    }

    #[test]
    fn personal_files_always_go_to_the_trash() {
        let personal = target("personal = true");
        assert_eq!(
            removal(&personal, false, Mode::Delete),
            Some(Removal::Trashed)
        );
        let large = target("strategy = { kind = \"large-files\", min_size_mb = 10 }");
        assert_eq!(removal(&large, false, Mode::Delete), Some(Removal::Trashed));
    }

    #[test]
    fn the_trash_is_emptied_not_trashed_again() {
        let plain = target("");
        assert_eq!(removal(&plain, true, Mode::Trash), Some(Removal::Deleted));
        assert_eq!(removal(&plain, false, Mode::Trash), Some(Removal::Trashed));
        assert_eq!(removal(&plain, false, Mode::Delete), Some(Removal::Deleted));
    }
}
