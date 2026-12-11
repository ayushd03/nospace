use rayon::prelude::*;
use std::collections::HashSet;
use std::fs::{self, Metadata};
use std::path::Path;
use std::sync::Mutex;

/// Hard-linked files already counted, by device and inode.
type Seen = Mutex<HashSet<(u64, u64)>>;

/// Disk space used by `path` and everything inside it, in bytes.
/// Symlinks are not followed and hard-linked files are counted once.
/// Sub-folders are measured in parallel.
pub fn size_of(path: &Path) -> u64 {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return 0;
    };
    let seen = Seen::default();
    let own = disk_usage(&meta, &seen);
    if meta.is_dir() {
        own + dir_size(path, &seen)
    } else {
        own
    }
}

fn dir_size(dir: &Path, seen: &Seen) -> u64 {
    let Ok(entries) = fs::read_dir(dir) else {
        return 0;
    };
    let mut total = 0;
    let mut subdirs = Vec::new();
    for entry in entries.flatten() {
        // `DirEntry::metadata` does not follow symlinks.
        let Ok(meta) = entry.metadata() else { continue };
        total += disk_usage(&meta, seen);
        if meta.is_dir() {
            subdirs.push(entry.path());
        }
    }
    total
        + subdirs
            .par_iter()
            .map(|subdir| dir_size(subdir, seen))
            .sum::<u64>()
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
