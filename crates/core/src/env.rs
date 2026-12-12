//! The machine a scan runs against. Passed explicitly so tests can fake it.

use std::collections::HashMap;
use std::path::PathBuf;

/// macOS keeps Mail, Messages, Safari data, the Trash and other apps' data
/// private until the user grants Full Disk Access. The privacy database itself
/// is only readable with that access, which makes it the usual check.
fn has_full_disk_access(os: Os) -> bool {
    os != Os::Macos
        || std::fs::File::open("/Library/Application Support/com.apple.TCC/TCC.db").is_ok()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Os {
    Macos,
    Linux,
    Windows,
}

impl Os {
    pub fn current() -> Os {
        if cfg!(target_os = "macos") {
            Os::Macos
        } else if cfg!(windows) {
            Os::Windows
        } else {
            Os::Linux
        }
    }
}

/// Environment variables a rule may reference as `${NAME}`.
pub const ALLOWED_VARS: &[&str] = &[
    "LOCALAPPDATA",
    "APPDATA",
    "TEMP",
    "TMPDIR",
    "XDG_CACHE_HOME",
    "XDG_DATA_HOME",
    "SYSTEM_TEMP",
    "APPLICATIONS",
];

/// Variables nospace sets itself, never read from the process environment.
/// `SYSTEM_TEMP` is the shared temp folder; `APPLICATIONS` is where macOS
/// apps live, and only whole apps may be removed from it.
const FIXED_VARS: &[(&str, &str, Os)] = &[
    ("SYSTEM_TEMP", "/tmp", Os::Macos),
    ("SYSTEM_TEMP", "/tmp", Os::Linux),
    ("APPLICATIONS", "/Applications", Os::Macos),
];

#[derive(Debug, Clone)]
pub struct Env {
    pub os: Os,
    pub home: PathBuf,
    pub vars: HashMap<String, PathBuf>,
    /// False on macOS until the user grants Full Disk Access. Targets that
    /// need it are skipped and reported as locked.
    pub full_disk_access: bool,
}

impl Env {
    /// The real machine. `None` when the home directory cannot be found.
    pub fn current() -> Option<Env> {
        let os = Os::current();
        let mut vars: HashMap<String, PathBuf> = ALLOWED_VARS
            .iter()
            .filter(|name| FIXED_VARS.iter().all(|(fixed, _, _)| fixed != *name))
            .filter_map(|name| {
                let path = PathBuf::from(std::env::var_os(name)?);
                path.is_absolute().then(|| (name.to_string(), path))
            })
            .collect();
        for (name, path, on) in FIXED_VARS {
            if *on == os {
                vars.insert(name.to_string(), PathBuf::from(path));
            }
        }
        Some(Env {
            os,
            home: dirs::home_dir()?,
            vars,
            full_disk_access: has_full_disk_access(os),
        })
    }

    /// A machine with nothing locked, for tests and other front ends.
    pub fn new(os: Os, home: impl Into<PathBuf>) -> Env {
        Env {
            os,
            home: home.into(),
            vars: HashMap::new(),
            full_disk_access: true,
        }
    }

    /// The same machine with Full Disk Access checked again, since the user
    /// can grant it while the app runs.
    pub fn refreshed(&self) -> Env {
        let mut env = self.clone();
        if env.os == Os::current() && env.os == Os::Macos {
            env.full_disk_access = has_full_disk_access(env.os);
        }
        env
    }

    /// Turns a rule pattern into a glob. `None` when it uses an unset variable.
    pub fn expand(&self, pattern: &str) -> Option<String> {
        // Absolute patterns pass validation only for read-only (report) targets.
        if pattern.starts_with('/') {
            return Some(pattern.to_string());
        }
        let (root, rest) = if let Some(rest) = pattern.strip_prefix('~') {
            (&self.home, rest)
        } else {
            let (name, rest) = pattern.strip_prefix("${")?.split_once('}')?;
            (self.vars.get(name)?, rest)
        };
        Some(format!(
            "{}{rest}",
            glob::Pattern::escape(&root.to_string_lossy())
        ))
    }

    /// Existing paths that match any of the patterns.
    pub fn resolve(&self, patterns: &[String]) -> Vec<PathBuf> {
        let mut paths: Vec<PathBuf> = patterns
            .iter()
            .filter_map(|pattern| glob::glob(&self.expand(pattern)?).ok())
            .flat_map(|matches| matches.flatten())
            .collect();
        paths.sort();
        paths.dedup();
        paths
    }
}
