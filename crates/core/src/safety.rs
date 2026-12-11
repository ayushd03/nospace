//! Guards that hold no matter what a rule file says.
//!
//! Patterns are checked when rules load; concrete paths are checked again
//! right before deletion.

use crate::env::{Env, ALLOWED_VARS};
use std::path::{Component, Path};

/// Home-relative folders that may never be removed as a whole.
const PROTECTED: &[&str] = &[
    "Applications",
    "Desktop",
    "Documents",
    "Downloads",
    "Library",
    "Library/Application Support",
    "Library/Caches",
    "Library/Containers",
    "Library/Group Containers",
    "Library/HTTPStorages",
    "Library/Logs",
    "Library/Mail",
    "Library/Messages",
    "Library/Mobile Documents",
    "Library/Preferences",
    "Library/Saved Application State",
    "Library/WebKit",
    "Library/Application Support/MobileSync",
    "Library/Application Support/MobileSync/Backup",
    "Movies",
    "Music",
    "Pictures",
    "Public",
    "AppData",
    ".cache",
    ".config",
    ".local",
    ".local/share",
    ".ssh",
    ".gnupg",
    ".Trash",
];

/// Variables that name a temporary folder: everything in them is disposable,
/// so `${VAR}/*` is allowed.
const TEMP_VARS: &[&str] = &["TMPDIR", "TEMP", "SYSTEM_TEMP"];

/// How a pattern's matches are used, which decides how broad it may be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    /// Matches are removed as they are.
    Remove,
    /// Matches are searched or checked before anything is offered.
    Search,
    /// Matches are only measured, never removed. May be absolute paths.
    ReadOnly,
}

/// Checks a rule pattern against what its matches will be used for.
pub fn validate_pattern(pattern: &str, scope: Scope) -> Result<(), String> {
    let fail = |why: &str| Err(format!("pattern `{pattern}` {why}"));
    let (in_home, var, tail) = if pattern == "~" {
        (true, None, "")
    } else if let Some(tail) = pattern.strip_prefix("~/") {
        (true, None, tail)
    } else if let Some((name, tail)) = pattern
        .strip_prefix("${")
        .and_then(|rest| rest.split_once("}/"))
    {
        if !ALLOWED_VARS.contains(&name) {
            return fail("uses a variable that is not allowed");
        }
        (false, Some(name), tail)
    } else if let (Scope::ReadOnly, Some(tail)) = (scope, pattern.strip_prefix('/')) {
        (false, None, tail)
    } else {
        return fail("must start with `~/` or `${VAR}/`");
    };
    if tail.split('/').any(|part| part == ".." || part == "**") {
        return fail("may not contain `..` or `**`");
    }
    let first = tail.split('/').next().unwrap_or("");
    let bare = first.is_empty() || first.chars().all(|c| matches!(c, '*' | '?'));
    let absolute = !in_home && var.is_none();
    if bare && absolute {
        return fail("is too broad");
    }
    if scope != Scope::Remove {
        return Ok(());
    }
    if bare && !var.is_some_and(|name| TEMP_VARS.contains(&name)) {
        return fail("is too broad");
    }
    if in_home && PROTECTED.contains(&tail.trim_end_matches('/')) {
        return fail("targets a protected folder");
    }
    Ok(())
}

/// Confirms `path` is somewhere nospace is allowed to delete from.
pub fn check_deletable(env: &Env, path: &Path) -> Result<(), String> {
    if !path.is_absolute() || path.components().any(|c| c == Component::ParentDir) {
        return Err("not a plain absolute path".into());
    }
    // Resolve the parent so a symlinked folder cannot lead outside the roots.
    // The last component is left alone: a symlink there is unlinked, not followed.
    let parent = path.parent().ok_or("has no parent folder")?;
    let name = path.file_name().ok_or("has no file name")?;
    let real = parent
        .canonicalize()
        .map_err(|e| format!("cannot resolve parent: {e}"))?
        .join(name);

    if let Some(rel) = strip_root(&real, &env.home) {
        let rel = rel.replace('\\', "/");
        if PROTECTED.contains(&rel.as_str()) {
            return Err("is a protected folder".into());
        }
        return Ok(());
    }
    for (name, root) in &env.vars {
        if let Some(rel) = strip_root(&real, root) {
            // Apps may be removed from Applications, nothing else.
            let whole_app = !rel.contains(['/', '\\']) && rel.ends_with(".app");
            if name == "APPLICATIONS" && !whole_app {
                return Err("only whole apps may be removed from Applications".into());
            }
            return Ok(());
        }
    }
    Err("is outside the home folder and known cache locations".into())
}

/// `path` relative to `root` when it lies strictly inside it.
fn strip_root(path: &Path, root: &Path) -> Option<String> {
    let root = root.canonicalize().ok()?;
    let rel = path.strip_prefix(root).ok()?;
    (!rel.as_os_str().is_empty()).then(|| rel.to_string_lossy().into_owned())
}
