//! The user's standing decisions about what to clean: some items always,
//! some never. Shared by every front end, so the command line and the menu
//! bar respect what the user chose in the window.

use crate::registry::config_dir;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Write};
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
    /// Folders whose contents every scan offers, such as video renders.
    /// See `Registry::with_folders`.
    pub folders: BTreeMap<String, String>,
}

impl Choices {
    pub fn load() -> io::Result<Choices> {
        let path = file().ok_or(io::ErrorKind::NotFound)?;
        Self::read(&path)
            .map_err(|error| io::Error::new(error.kind(), format!("{}: {error}", path.display())))
    }

    fn read(path: &Path) -> io::Result<Choices> {
        match fs::read(path) {
            Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(error),
        }
    }

    pub fn save(&self) -> io::Result<()> {
        save_json(&file().ok_or(io::ErrorKind::NotFound)?, self)
    }

    pub fn always_cleans(&self, row: &str, path: &Path) -> bool {
        listed(&self.always, row, path)
    }

    pub fn never_cleans(&self, row: &str, path: &Path) -> bool {
        listed(&self.never, row, path)
    }

    pub(crate) fn never_paths(&self) -> impl Iterator<Item = &Path> {
        self.never
            .keys()
            .map(Path::new)
            .filter(|path| path.is_absolute())
    }
}

fn listed(list: &BTreeMap<String, String>, row: &str, path: &Path) -> bool {
    !list.is_empty() && (list.contains_key(row) || list.contains_key(&*path.to_string_lossy()))
}

fn file() -> Option<PathBuf> {
    Some(config_dir()?.join(FILE))
}

pub fn save_json(path: &Path, value: &impl Serialize) -> io::Result<()> {
    let dir = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
    fs::create_dir_all(dir)?;
    let mut pending = tempfile::NamedTempFile::new_in(dir)?;
    pending.write_all(&serde_json::to_vec_pretty(value)?)?;
    pending.as_file().sync_all()?;
    pending.persist(path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_choices_are_empty_but_corruption_is_not_ignored() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FILE);
        assert_eq!(Choices::read(&path).unwrap(), Choices::default());
        fs::write(&path, br#"{"never":"#).unwrap();
        assert!(Choices::read(&path).is_err());
        let mut choices = Choices::default();
        choices.never.insert("example/cache".into(), "Cache".into());
        save_json(&path, &choices).unwrap();
        assert_eq!(Choices::read(&path).unwrap(), choices);
    }
}
