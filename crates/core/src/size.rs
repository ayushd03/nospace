use rayon::prelude::*;
use std::collections::HashSet;
use std::fs::{self, Metadata};
use std::path::Path;
use std::sync::Mutex;
use std::time::SystemTime;

/// Hard-linked files already counted, by device and inode.
type Seen = Mutex<HashSet<(u64, u64)>>;

/// Disk space used by `path` and everything inside it, in bytes.
/// Symlinks are not followed and hard-linked files are counted once.
/// Sub-folders are measured in parallel.
pub fn size_of(path: &Path) -> u64 {
    usage_of(path).bytes
}

pub(crate) fn usage_of(path: &Path) -> Usage {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return Usage {
            incomplete: true,
            ..Usage::default()
        };
    };
    Sizing::new(&meta).measure(path, &meta)
}

#[derive(Default)]
pub(crate) struct Usage {
    pub bytes: u64,
    pub incomplete: bool,
    pub newest: Option<SystemTime>,
}

impl Usage {
    fn merge(&mut self, other: Self) {
        self.bytes = self.bytes.saturating_add(other.bytes);
        self.incomplete |= other.incomplete;
        self.newest = self.newest.max(other.newest);
    }
}

/// Share across sibling measurements so hard links contribute once to the map.
pub(crate) struct Sizing {
    device: u64,
    seen: Seen,
}

impl Sizing {
    pub(crate) fn new(meta: &Metadata) -> Self {
        Self {
            device: device(meta),
            seen: Seen::default(),
        }
    }

    pub(crate) fn includes(&self, meta: &Metadata) -> bool {
        device(meta) == self.device
    }

    pub(crate) fn measure(&self, path: &Path, meta: &Metadata) -> Usage {
        let mut usage = Usage {
            bytes: disk_usage(meta, &self.seen),
            incomplete: false,
            newest: meta.modified().ok(),
        };
        if meta.is_dir() {
            usage.merge(self.dir_size(path));
        }
        usage
    }

    fn dir_size(&self, dir: &Path) -> Usage {
        let Ok(entries) = fs::read_dir(dir) else {
            return Usage {
                incomplete: true,
                ..Usage::default()
            };
        };
        let mut total = Usage::default();
        let mut subdirs = Vec::new();
        for entry in entries {
            // `DirEntry::metadata` does not follow symlinks.
            let Ok((entry, meta)) =
                entry.and_then(|entry| entry.metadata().map(|meta| (entry, meta)))
            else {
                total.incomplete = true;
                continue;
            };
            if !self.includes(&meta) {
                total.incomplete = true;
                continue;
            }
            total.newest = total.newest.max(meta.modified().ok());
            total.bytes = total.bytes.saturating_add(disk_usage(&meta, &self.seen));
            if meta.is_dir() {
                subdirs.push(entry.path());
            }
        }
        total.merge(
            subdirs
                .par_iter()
                .map(|subdir| self.dir_size(subdir))
                .reduce(Usage::default, |mut a, b| {
                    a.merge(b);
                    a
                }),
        );
        total
    }
}

#[cfg(unix)]
pub(crate) fn device(meta: &Metadata) -> u64 {
    use std::os::unix::fs::MetadataExt;
    meta.dev()
}

#[cfg(not(unix))]
pub(crate) fn device(_meta: &Metadata) -> u64 {
    0
}

#[cfg(unix)]
fn disk_usage(meta: &Metadata, seen: &Seen) -> u64 {
    use std::os::unix::fs::MetadataExt;
    if !meta.is_dir() && meta.nlink() > 1 {
        let mut seen = seen.lock().unwrap_or_else(|e| e.into_inner());
        if !seen.insert((meta.dev(), meta.ino())) {
            return 0;
        }
    }
    meta.blocks() * 512
}

#[cfg(not(unix))]
fn disk_usage(meta: &Metadata, _seen: &Seen) -> u64 {
    if meta.is_file() {
        meta.len()
    } else {
        0
    }
}
