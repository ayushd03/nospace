//! Guards that hold no matter what a rule file says.
//!
//! Patterns are checked when rules load; concrete paths are checked again
//! right before deletion.

use crate::env::{Env, Os, ALLOWED_VARS};
use std::collections::HashSet;
use std::fs::{self, Metadata};
use std::path::{Component, Path, PathBuf};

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

/// These locations are managed by their apps, even if read-only discovery is
/// unable to list them. Their parents cannot be removed as a shortcut.
const PRIVATE_LIBRARIES: &[&str] = &[
    "Library/Mail",
    "Library/Messages",
    "Library/Mobile Documents",
    ".ssh",
    ".gnupg",
];

const LIBRARY_PACKAGES: &[&str] = &["photoslibrary", "musiclibrary", "tvlibrary"];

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
    PathGuard::new(env).check(path, &metadata(path)?)
}

fn metadata(path: &Path) -> Result<Metadata, String> {
    fs::symlink_metadata(path).map_err(|e| format!("cannot inspect path: {e}"))
}

pub(crate) fn plain_absolute(path: &Path) -> Result<(), String> {
    if !path.is_absolute() || path.components().any(|c| c == Component::ParentDir) {
        return Err("not a plain absolute path".into());
    }
    Ok(())
}

fn resolved(path: &Path) -> Result<PathBuf, String> {
    plain_absolute(path)?;
    // Resolve the parent so a symlinked folder cannot lead outside the roots.
    // The last component is left alone: a symlink there is unlinked, not followed.
    let parent = path.parent().ok_or("has no parent folder")?;
    let name = path.file_name().ok_or("has no file name")?;
    Ok(parent
        .canonicalize()
        .map_err(|e| format!("cannot resolve parent: {e}"))?
        .join(name))
}

/// Component-aware overlap checks with the configured preservation paths.
#[derive(Default)]
pub(crate) struct ProtectedPaths {
    paths: HashSet<PathBuf>,
    ancestors: HashSet<PathBuf>,
}

impl ProtectedPaths {
    pub(crate) fn insert(&mut self, path: PathBuf) {
        self.ancestors
            .extend(path.ancestors().skip(1).map(Path::to_path_buf));
        self.paths.insert(path);
    }

    pub(crate) fn overlaps(&self, path: &Path) -> bool {
        self.ancestors.contains(path) || path.ancestors().any(|dir| self.paths.contains(dir))
    }
}

pub(crate) fn path_key(path: &Path, os: Os) -> PathBuf {
    if os != Os::Linux && path.to_str().is_some() {
        return PathBuf::from(path.to_string_lossy().to_lowercase());
    }
    path.to_path_buf()
}

pub(crate) struct PathGuard<'a> {
    env: &'a Env,
    home: PathBuf,
    roots: Vec<(&'a str, PathBuf)>,
    protected: ProtectedPaths,
    protected_folders: HashSet<PathBuf>,
    trash_roots: [PathBuf; 2],
    owner: Option<u32>,
    home_device: Option<u64>,
}

impl<'a> PathGuard<'a> {
    pub(crate) fn new(env: &'a Env) -> Self {
        let home = env.home.canonicalize().unwrap_or_else(|_| env.home.clone());
        let roots = env
            .vars
            .iter()
            .filter_map(|(name, root)| Some((name.as_str(), root.canonicalize().ok()?)))
            .collect();
        let protected_folders = PROTECTED
            .iter()
            .flat_map(|path| {
                [
                    path_key(&env.home.join(path), env.os),
                    path_key(&home.join(path), env.os),
                ]
            })
            .collect();
        let mut guard = Self {
            env,
            trash_roots: [".Trash", ".local/share/Trash"]
                .map(|dir| path_key(&home.join(dir), env.os)),
            home,
            roots,
            protected_folders,
            protected: ProtectedPaths::default(),
            owner: crate::discover::home_owner(env),
            home_device: fs::metadata(&env.home)
                .ok()
                .map(|meta| crate::size::device(&meta)),
        };
        for rel in PRIVATE_LIBRARIES {
            guard.protect(&env.home.join(rel));
        }
        guard
    }

    pub(crate) fn protect(&mut self, path: &Path) {
        self.protected.insert(path_key(path, self.env.os));
        if let Ok(real) = path.canonicalize().or_else(|_| resolved(path)) {
            self.protected.insert(path_key(&real, self.env.os));
        } else {
            // A saved path may not exist yet. Resolve its nearest existing
            // ancestor so an alias to it still cannot remove that ancestor.
            for parent in path.ancestors().skip(1) {
                if let (Ok(real), Ok(tail)) = (parent.canonicalize(), path.strip_prefix(parent)) {
                    self.protected
                        .insert(path_key(&real.join(tail), self.env.os));
                    break;
                }
            }
        }
    }

    pub(crate) fn check_path(&self, path: &Path) -> Result<(), String> {
        self.check(path, &metadata(path)?)
    }

    pub(crate) fn check(&self, path: &Path, meta: &Metadata) -> Result<(), String> {
        let real = resolved(path)?;
        self.check_resolved(path, &real, meta)
    }

    fn check_resolved(&self, path: &Path, real: &Path, meta: &Metadata) -> Result<(), String> {
        if let Ok(rel) = path.strip_prefix(&self.env.home) {
            if path_key(real, self.env.os) != path_key(&self.home.join(rel), self.env.os) {
                return Err("resolves through a linked folder".into());
            }
        }
        for candidate in [path, real] {
            let key = path_key(candidate, self.env.os);
            if self.protected_folders.contains(&key) || self.protected.overlaps(&key) {
                return Err("contains, or is inside, a protected location".into());
            }
            if candidate
                .ancestors()
                .skip(1)
                .any(|dir| extension_is(dir, &["app"]))
                || candidate
                    .ancestors()
                    .any(|dir| extension_is(dir, LIBRARY_PACKAGES))
            {
                return Err("is part of an app bundle or a protected library".into());
            }
        }
        if path_key(real, self.env.os) == path_key(&self.home, self.env.os) {
            return Err("is your home folder".into());
        }
        if real.starts_with(&self.home) {
            return Ok(());
        }
        if path.starts_with(&self.env.home) {
            return Err("resolves outside your home folder".into());
        }
        if !crate::discover::metadata_owned_by(meta, self.owner) {
            return Err("belongs to another user".into());
        }
        if let Some((_, root)) = self.roots.iter().find(|(name, _)| *name == "APPLICATIONS") {
            if let Ok(rel) = real.strip_prefix(root) {
                return if rel.components().count() == 1 && extension_is(rel, &["app"]) {
                    Ok(())
                } else {
                    Err("only whole apps may be removed from Applications".into())
                };
            }
        }
        if self
            .roots
            .iter()
            .any(|(_, root)| real != root && real.starts_with(root))
        {
            return Ok(());
        }
        Err("is outside the home folder and known cache locations".into())
    }

    pub(crate) fn check_tracked_folder(&self, path: &Path) -> Result<(), String> {
        let meta = metadata(path)?;
        let real = resolved(path)?;
        self.check_resolved(path, &real, &meta)?;
        self.check_trackable(path, &real, &meta)
    }

    fn check_trackable(&self, path: &Path, real: &Path, meta: &Metadata) -> Result<(), String> {
        let rel = path
            .strip_prefix(&self.env.home)
            .map_err(|_| "is outside your home folder")?;
        if !meta.is_dir()
            || real != self.home.join(rel)
            || extension_is(path, &["app"])
            || self.home_device != Some(crate::size::device(meta))
            || self.in_trash(real)
        {
            return Err("must be a regular folder inside your home folder".into());
        }
        Ok(())
    }

    pub(crate) fn map_eligibility(&self, path: &Path, meta: &Metadata) -> (bool, bool) {
        let Ok(real) = resolved(path) else {
            return (false, false);
        };
        self.map_eligibility_resolved(path, &real, meta)
    }

    pub(crate) fn map_eligibility_resolved(
        &self,
        path: &Path,
        real: &Path,
        meta: &Metadata,
    ) -> (bool, bool) {
        // Use the same eligibility for the row and the Trash command. Trash
        // contents cannot be moved there again.
        let deletable = !self.in_trash(real)
            && self.home_device == Some(crate::size::device(meta))
            && self.check_resolved(path, real, meta).is_ok();
        (
            deletable,
            deletable && self.check_trackable(path, real, meta).is_ok(),
        )
    }

    fn in_trash(&self, path: &Path) -> bool {
        let key = path_key(path, self.env.os);
        self.trash_roots.iter().any(|dir| key.starts_with(dir))
    }
}

fn extension_is(path: &Path, extensions: &[&str]) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            extensions
                .iter()
                .any(|known| ext.eq_ignore_ascii_case(known))
        })
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::MetadataExt;

    #[test]
    fn map_uses_ownership_outside_home() {
        let fixtures = tempfile::tempdir().unwrap();
        let home = fixtures.path().join("home");
        let temp = fixtures.path().join("shared-temp");
        fs::create_dir(&home).unwrap();
        fs::create_dir(&temp).unwrap();
        let file = temp.join("other-user");
        fs::write(&file, b"keep").unwrap();
        let meta = fs::symlink_metadata(&file).unwrap();
        let mut env = Env::new(Os::current(), home);
        env.vars.insert("SYSTEM_TEMP".into(), temp);
        let mut guard = PathGuard::new(&env);
        assert!(guard.map_eligibility(&file, &meta).0);
        guard.owner = Some(meta.uid() ^ 1);
        assert!(!guard.map_eligibility(&file, &meta).0);
    }
}
