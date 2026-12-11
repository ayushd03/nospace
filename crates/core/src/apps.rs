//! What macOS knows about installed apps, read from Spotlight. Used to find
//! apps nobody opens and data left behind by apps that are gone. Everything
//! here answers "not sure" by keeping the item out of the results.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::Command;

const APP_QUERY: &str = "kMDItemContentType == 'com.apple.application-bundle'";
const ID_ATTR: &str = "kMDItemCFBundleIdentifier";

/// With fewer apps than this, Spotlight is off or still indexing, and every
/// app would look uninstalled.
const MIN_KNOWN_APPS: usize = 20;

/// Our own data, which must not show up as a leftover in development builds.
const OWN_ID: &str = "io.github.ayushd03.nospace";

/// Apps that ship with macOS or are better handled by other rules.
fn is_system_app(id: &str) -> bool {
    id == "com.apple.safari" || id.starts_with("com.apple.installassistant")
}

/// Apps from `apps` not opened, nor added, within `days`, and not running.
/// Apps Spotlight does not know are left out.
pub fn unused(apps: Vec<PathBuf>, days: u32) -> Vec<PathBuf> {
    if !cfg!(target_os = "macos") || apps.is_empty() {
        return Vec::new();
    }
    let ids = bundle_ids();
    if ids.len() < MIN_KNOWN_APPS {
        return Vec::new();
    }
    let recent = find(&format!(
        "{APP_QUERY} && (kMDItemLastUsedDate >= $time.today(-{days}) || kMDItemDateAdded >= $time.today(-{days}))"
    ));
    let running = running_executables();
    apps.into_iter()
        .filter(|app| {
            ids.get(app).is_some_and(|id| !is_system_app(id))
                && !recent.contains(app)
                && !running.iter().any(|exe| exe.starts_with(app))
        })
        .collect()
}

/// Folders from `candidates` named after an app whose vendor has no app
/// installed any more. The app must also have left its preferences file:
/// command-line tools use bundle-id names too (a login token, say), but only
/// apps write preferences, so this keeps their data out.
pub fn leftovers(candidates: Vec<PathBuf>, home: &Path) -> Vec<PathBuf> {
    if !cfg!(target_os = "macos") || candidates.is_empty() {
        return Vec::new();
    }
    let ids = bundle_ids();
    if ids.len() < MIN_KNOWN_APPS {
        return Vec::new();
    }
    let vendors: HashSet<String> = ids.values().filter_map(|id| vendor(id)).collect();
    let preferences = home.join("Library/Preferences");
    candidates
        .into_iter()
        .filter(|path| {
            let Some(name) = path.file_name().map(|name| name.to_string_lossy()) else {
                return false;
            };
            let name = strip_suffix(&name);
            bundle_id(name).is_some_and(|id| is_leftover(&id, &vendors))
                && preferences.join(format!("{name}.plist")).is_file()
        })
        .collect()
}

/// `com.foo.bar` from `com.foo.bar.savedState`.
fn strip_suffix(name: &str) -> &str {
    [".savedState", ".binarycookies"]
        .iter()
        .find_map(|suffix| name.strip_suffix(suffix))
        .unwrap_or(name)
}

/// The bundle id a Library folder or file is named after, lowercased.
fn bundle_id(name: &str) -> Option<String> {
    let id = strip_suffix(name).to_ascii_lowercase();
    let parts: Vec<&str> = id.split('.').collect();
    let plain = |part: &&str| {
        !part.is_empty()
            && part
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    };
    // Reverse-DNS: a short alphabetic top-level domain, then at least two labels.
    let domain = parts[0].len() <= 6 && parts[0].chars().all(|c| c.is_ascii_lowercase());
    (parts.len() >= 3 && domain && parts.iter().all(plain)).then_some(id)
}

/// `com.vendor` from `com.vendor.app`.
fn vendor(id: &str) -> Option<String> {
    let mut parts = id.split('.');
    Some(format!("{}.{}", parts.next()?, parts.next()?))
}

/// Matching on the vendor, not the exact id, keeps the data of helpers and
/// sibling apps (`com.vendor.helper` next to `com.vendor.app`).
fn is_leftover(id: &str, installed_vendors: &HashSet<String>) -> bool {
    !id.starts_with("com.apple.")
        && !id.starts_with(OWN_ID)
        && vendor(id).is_some_and(|vendor| !installed_vendors.contains(&vendor))
}

/// Every app Spotlight knows, with its bundle id lowercased.
fn bundle_ids() -> HashMap<PathBuf, String> {
    let Some(out) = run("mdfind", &["-attr", ID_ATTR, APP_QUERY]) else {
        return HashMap::new();
    };
    out.lines()
        .filter_map(|line| {
            let (left, id) = line.rsplit_once(" = ")?;
            let path = left.trim_end().strip_suffix(ID_ATTR)?.trim_end();
            (id != "(null)").then(|| (PathBuf::from(path), id.trim().to_ascii_lowercase()))
        })
        .collect()
}

fn find(query: &str) -> HashSet<PathBuf> {
    run("mdfind", &[query])
        .map(|out| out.lines().map(PathBuf::from).collect())
        .unwrap_or_default()
}

/// Executables of every running process. An app with one inside is in use.
fn running_executables() -> Vec<PathBuf> {
    run("ps", &["-axo", "comm="])
        .map(|out| {
            out.lines()
                .map(|line| Path::new(line.trim()).to_path_buf())
                .collect()
        })
        .unwrap_or_default()
}

fn run(program: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(program).args(args).output().ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_bundle_ids_from_library_names() {
        assert_eq!(bundle_id("com.foo.Bar").as_deref(), Some("com.foo.bar"));
        assert_eq!(
            bundle_id("com.foo.bar.savedState").as_deref(),
            Some("com.foo.bar")
        );
        for name in [
            "Google",
            "com.foo",
            "UBF8T346G9.com.foo.bar",
            "a..b.c",
            "node-gyp",
        ] {
            assert_eq!(bundle_id(name), None, "{name}");
        }
    }

    #[test]
    fn leftovers_need_every_app_of_the_vendor_gone() {
        let installed: HashSet<String> = ["com.tinyspeck", "org.videolan"]
            .iter()
            .map(|vendor| vendor.to_string())
            .collect();
        assert!(is_leftover("com.gone.app", &installed));
        assert!(!is_leftover("com.tinyspeck.slackmacgap.helper", &installed));
        assert!(!is_leftover("com.apple.gone", &installed));
        assert!(!is_leftover("io.github.ayushd03.nospace", &installed));
    }
}
