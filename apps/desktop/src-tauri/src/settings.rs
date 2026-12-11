//! User preferences, stored as JSON next to the user's rules.

use nospace_core::Mode;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io;
use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /// Notify when free space drops below `threshold_gb`, or falls quickly.
    pub alert: bool,
    pub threshold_gb: u64,
    /// When space runs low, clean the safe items without asking.
    pub auto_clean: bool,
    /// Closing the window leaves the app watching from the menu bar.
    pub keep_running: bool,
    pub launch_at_login: bool,
    /// How the window and the menu bar remove things.
    pub mode: Mode,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            alert: true,
            threshold_gb: 20,
            auto_clean: false,
            keep_running: true,
            launch_at_login: false,
            mode: Mode::Delete,
        }
    }
}

impl Settings {
    /// Missing or unreadable settings fall back to the defaults.
    pub fn load() -> Settings {
        file()
            .and_then(|path| fs::read_to_string(path).ok())
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) -> io::Result<()> {
        write_json("settings.json", self)
    }

    /// The alert level in bytes.
    pub fn threshold(&self) -> u64 {
        self.threshold_gb.clamp(1, 100_000) * 1_000_000_000
    }
}

fn file() -> Option<PathBuf> {
    Some(nospace_core::config_dir()?.join("settings.json"))
}

pub fn read_json<T: for<'de> Deserialize<'de>>(name: &str) -> Option<T> {
    let text = fs::read_to_string(nospace_core::config_dir()?.join(name)).ok()?;
    serde_json::from_str(&text).ok()
}

pub fn write_json<T: Serialize>(name: &str, value: &T) -> io::Result<()> {
    let dir = nospace_core::config_dir().ok_or(io::ErrorKind::NotFound)?;
    fs::create_dir_all(&dir)?;
    fs::write(dir.join(name), serde_json::to_vec_pretty(value)?)
}
