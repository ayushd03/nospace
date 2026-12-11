//! The user's standing decisions about what to clean: some items always,
//! some never. Shared by every front end, so the command line and the menu
//! bar respect what the user chose in the window.

use crate::registry::config_dir;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

const FILE: &str = "choices.json";

/// Keys are an item's absolute path, or `rule/target` for a whole row.
/// Values are labels the settings screen shows.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Choices {
    /// Treated as safe: ticked by default and part of unattended cleaning.
    pub always: BTreeMap<String, String>,
    /// Hidden from every scan and never removed.
    pub never: BTreeMap<String, String>,
}

impl Choices {
    /// Missing or unreadable choices mean none were made.
    pub fn load() -> Choices {
        file()
            .and_then(|path| fs::read_to_string(path).ok())
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) -> io::Result<()> {
        let path = file().ok_or(io::ErrorKind::NotFound)?;
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        fs::write(path, serde_json::to_vec_pretty(self)?)
    }

    pub fn always_cleans(&self, row: &str, path: &Path) -> bool {
        listed(&self.always, row, path)
    }

    pub fn never_cleans(&self, row: &str, path: &Path) -> bool {
        listed(&self.never, row, path)
    }
}

fn listed(list: &BTreeMap<String, String>, row: &str, path: &Path) -> bool {
    !list.is_empty() && (list.contains_key(row) || list.contains_key(&*path.to_string_lossy()))
}

fn file() -> Option<PathBuf> {
    Some(config_dir()?.join(FILE))
}
