//! Space only the user can reclaim. nospace reports it but never touches it:
//! it belongs to the system or to an app that should remove it itself.

use crate::env::{Env, Os};
use crate::rule::{Category, Rule, Target};
use serde::Serialize;
use std::process::Command;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Advice {
    pub id: String,
    /// The rule it came from, for the icon. Equal to `id` for built-in advice.
    pub rule_id: String,
    pub category: Category,
    pub title: String,
    /// What the user should do, in one or two sentences.
    pub detail: String,
    /// Measured allocation. Zero when a useful size is unavailable.
    pub size: u64,
    /// Label for the button that takes the user to the right place.
    pub action: Option<String>,
    /// Where that button leads. Front ends must only open links they trust.
    pub link: Option<String>,
}

/// Below this, a `report` target is not worth showing.
pub const MIN_ADVICE_SIZE: u64 = 1_000_000_000;

const PRIVACY_LINK: &str =
    "x-apple.systempreferences:com.apple.preference.security?Privacy_AllFiles";
const TIME_MACHINE_LINK: &str =
    "x-apple.systempreferences:com.apple.Time-Machine-Settings.extension";

/// Turns a measured `report` target into advice.
pub fn from_target(rule: &Rule, target: &Target, size: u64) -> Advice {
    let (action, link, hide_size) = match &target.strategy {
        crate::rule::Strategy::Report {
            action,
            link,
            hide_size,
        } => (action.clone(), link.clone(), *hide_size),
        _ => (None, None, false),
    };
    Advice {
        id: format!("{}/{}", rule.id, target.id),
        rule_id: rule.id.clone(),
        category: rule.category,
        title: target.name.clone(),
        detail: target.impact.clone(),
        size: if hide_size { 0 } else { size },
        action,
        link,
    }
}

/// Places people recognise, named first when listing what is locked.
const WELL_KNOWN: &[&str] = &[
    "Trash",
    "Messages",
    "Mail",
    "Photos",
    "Safari",
    "iPhone and iPad",
];

/// Names the places a scan skipped for lack of Full Disk Access.
pub fn full_disk_access(locked: &[String]) -> Option<Advice> {
    let mut locked = locked.to_vec();
    locked.sort_by_key(|name| {
        WELL_KNOWN
            .iter()
            .position(|known| known == name)
            .unwrap_or(WELL_KNOWN.len())
    });
    let names = match locked.as_slice() {
        [] => return None,
        [one] => one.clone(),
        [first, second] => format!("{first} and {second}"),
        [first, second, third] => format!("{first}, {second} and {third}"),
        [first, second, third, rest @ ..] => {
            format!("{first}, {second}, {third} and {} more", rest.len())
        }
    };
    Some(Advice {
        id: "full-disk-access".into(),
        rule_id: "full-disk-access".into(),
        category: Category::System,
        title: format!(
            "Allow Full Disk Access to check {} more {}",
            locked.len(),
            if locked.len() == 1 { "place" } else { "places" }
        ),
        detail: format!(
            "macOS hides {names} from apps until you allow it. \
             Turn on nospace in Full Disk Access, then reopen it."
        ),
        size: 0,
        action: Some("Open Privacy Settings".into()),
        link: Some(PRIVACY_LINK.into()),
    })
}

/// Checks that need the operating system rather than a rule file.
pub fn system(env: &Env) -> Vec<Advice> {
    let mut list = Vec::new();
    if env.os == Os::Macos {
        list.extend(time_machine_snapshots(env));
    }
    list
}

/// Local snapshots keep deleted files on disk, which is why cleaning can free
/// less than expected. Only worth saying when space is short.
fn time_machine_snapshots(env: &Env) -> Option<Advice> {
    let disk = crate::disk_info(&env.home).ok()?;
    if disk.free.saturating_mul(5) > disk.total {
        return None;
    }
    let out = Command::new("tmutil")
        .args(["listlocalsnapshots", "/"])
        .output()
        .ok()?;
    let count = String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter(|line| line.contains("com.apple.TimeMachine."))
        .count();
    (count > 0).then(|| Advice {
        id: "time-machine-snapshots".into(),
        rule_id: "time-machine-snapshots".into(),
        category: Category::Backup,
        title: format!(
            "Time Machine holds {count} local {}",
            if count == 1 { "snapshot" } else { "snapshots" }
        ),
        detail: "They keep recently deleted files on disk, so cleaning can free less than shown \
                 for a while. macOS removes them when space runs short; \
                 `tmutil deletelocalsnapshots /` in Terminal removes them now."
            .into(),
        size: 0,
        action: Some("Open Time Machine".into()),
        link: Some(TIME_MACHINE_LINK.into()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn staged_update_advice_omits_apfs_allocation() {
        let registry = crate::Registry::builtin().unwrap();
        let rule = registry
            .rules()
            .iter()
            .find(|rule| rule.id == "macos-update")
            .unwrap();
        let advice = from_target(rule, &rule.targets[0], 9_000_000_000);
        assert_eq!(advice.size, 0);
        assert_eq!(advice.action.as_deref(), Some("Open Software Update"));
    }
}
