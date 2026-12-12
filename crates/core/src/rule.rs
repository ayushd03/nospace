//! The rule file schema. One TOML file describes one tool; see `docs/RULES.md`.

use crate::env::Os;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    pub id: String,
    pub name: String,
    pub category: Category,
    pub targets: Vec<Target>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Category {
    Browser,
    Ide,
    PackageManager,
    DevTool,
    AiModel,
    App,
    Messaging,
    Media,
    Backup,
    Cloud,
    Game,
    VirtualMachine,
    Project,
    System,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Target {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub safety: Safety,
    /// What the user loses or has to redo after cleaning. Shown in the UI.
    /// For `report` targets, what the user can do instead.
    pub impact: String,
    pub paths: PlatformPaths,
    /// Patterns, in the same form as `paths`, for matches to leave out.
    #[serde(default)]
    pub exclude: Vec<String>,
    #[serde(default)]
    pub strategy: Strategy,
    /// Only offer items last modified at least this many days ago. For
    /// `unused-apps`, how long an app must have gone unopened.
    #[serde(default)]
    pub min_age_days: u32,
    /// Also offer items newer than `min_age_days`, marked recent: they are
    /// never ticked for the user and never cleaned unattended.
    #[serde(default)]
    pub show_recent: bool,
    /// A catch-all: reports only what no other rule reports, so a specific
    /// rule always wins where the two overlap.
    #[serde(default)]
    pub fallback: bool,
    /// macOS hides these locations until the user grants Full Disk Access.
    /// Without it the target is skipped and the user is told what is missing.
    #[serde(default)]
    pub needs_full_disk_access: bool,
    /// The user's own files. Always moved to the trash, never deleted outright.
    #[serde(default)]
    pub personal: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Safety {
    /// Regenerates on its own; selected by default.
    Safe,
    /// Costly to restore or possibly wanted; the user must opt in.
    #[default]
    Caution,
}

/// Path patterns per operating system. `all` applies everywhere.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlatformPaths {
    #[serde(default)]
    pub all: Vec<String>,
    #[serde(default)]
    pub macos: Vec<String>,
    #[serde(default)]
    pub linux: Vec<String>,
    #[serde(default)]
    pub windows: Vec<String>,
}

impl PlatformPaths {
    pub fn for_os(&self, os: Os) -> Vec<String> {
        let specific = match os {
            Os::Macos => &self.macos,
            Os::Linux => &self.linux,
            Os::Windows => &self.windows,
        };
        self.all.iter().chain(specific).cloned().collect()
    }

    pub fn iter_all(&self) -> impl Iterator<Item = &String> {
        self.all
            .iter()
            .chain(&self.macos)
            .chain(&self.linux)
            .chain(&self.windows)
    }
}

/// How path matches turn into removable items.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub enum Strategy {
    /// Every match is an item.
    #[default]
    Remove,
    /// Matches that are linked git worktrees with no uncommitted changes.
    /// Removed through `git worktree remove`, so git has the final say.
    GitWorktrees,
    /// All matches except the `keep` most recently modified.
    KeepNewest { keep: usize },
    /// Matches are search roots. Finds build folders (`dir`) inside projects
    /// identified by a `marker` file, skipping recently touched projects.
    ProjectArtifacts {
        artifacts: Vec<Artifact>,
        #[serde(default = "default_max_depth")]
        max_depth: usize,
    },
    /// Matches are search roots. Finds single files of at least `min_size_mb`.
    /// These are the user's own files, so they always go to the trash.
    LargeFiles {
        min_size_mb: u64,
        #[serde(default = "default_max_depth")]
        max_depth: usize,
    },
    /// Read-only. Matches are measured and shown under "Needs you", with an
    /// optional button that opens the System Settings pane where the user can
    /// act. nospace never removes them, so paths may be absolute.
    Report {
        #[serde(default)]
        action: Option<String>,
        #[serde(default)]
        link: Option<String>,
        /// Allocation can include blocks shared with other files.
        #[serde(default, rename = "hide_size")]
        hide_size: bool,
    },
    /// Matches are `.app` bundles. Keeps apps that Spotlight says were last
    /// opened, or added, more than `min_age_days` ago and that are not running.
    UnusedApps,
    /// Matches are folders named by an app's bundle id. Keeps those whose
    /// app, and every other app from the same vendor, is no longer installed.
    AppLeftovers,
}

impl Strategy {
    /// True when matches are inspected before anything is offered, so the
    /// patterns themselves may be broad.
    pub fn is_guarded(&self) -> bool {
        !matches!(self, Strategy::Remove | Strategy::KeepNewest { .. })
    }
}

fn default_max_depth() -> usize {
    5
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Artifact {
    /// Folder name to remove, e.g. `node_modules`.
    pub dir: String,
    /// Path, relative to the project folder, that proves what `dir` is.
    pub marker: String,
}
