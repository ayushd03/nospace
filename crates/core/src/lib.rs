//! nospace core: rule-driven discovery and safe removal of regenerable files.
//!
//! The flow is `Registry` (what could be cleaned) -> `scan` (what is actually
//! on this machine) -> `clean` (remove a user-approved subset). Front ends
//! (CLI, desktop app) only call these three and render the results.

mod advice;
mod apps;
mod choices;
mod clean;
mod discover;
mod env;
mod error;
pub mod map;
mod registry;
mod rule;
pub mod safety;
mod scan;
mod size;

pub use advice::Advice;
pub use choices::{save_json, Choices};
pub use clean::{
    clean, clean_bulk, clean_reviewed, trash, CleanProgress, Mode, Outcome, Selection,
};
pub use discover::discover;
pub use env::{Env, Os, ALLOWED_VARS};
pub use error::Error;
pub use registry::{config_dir, parse_rule, Registry};
pub use rule::{Artifact, Category, PlatformPaths, Rule, Safety, Strategy, Target};
pub use scan::{scan, Item, Progress, Report, RuleReport, TargetReport};
pub use size::size_of;

use serde::Serialize;
use std::path::Path;

/// Capacity of the volume that holds `path`, in bytes.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct DiskInfo {
    pub total: u64,
    pub free: u64,
}

pub fn disk_info(path: &Path) -> std::io::Result<DiskInfo> {
    Ok(DiskInfo {
        total: fs4::total_space(path)?,
        free: fs4::available_space(path)?,
    })
}
