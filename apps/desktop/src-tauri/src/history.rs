//! Remembers how large each rule was a while ago, so a scan can say what grew.

use crate::settings::{read_json, write_json};
use nospace_core::Report;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Growth smaller than this is noise.
const NOTABLE: u64 = 500_000_000;
/// A baseline older than this is replaced, so "grew" always means recently.
const MAX_AGE_MS: u64 = 12 * 60 * 60 * 1000;
const FILE: &str = "baseline.json";

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Baseline {
    /// Unix time in milliseconds; zero means there is no baseline yet.
    at: u64,
    sizes: HashMap<String, u64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Growth {
    pub rule_id: String,
    pub name: String,
    pub bytes: u64,
}

impl Baseline {
    pub fn load() -> Baseline {
        read_json(FILE).unwrap_or_default()
    }

    /// Rules that grew since the baseline, largest first, and when the
    /// baseline was taken. Starts a new baseline when there is none or it is old.
    pub fn compare(&mut self, report: &Report, now: u64) -> (Vec<Growth>, Option<u64>) {
        let since = self.valid_since(now);
        let mut growth: Vec<Growth> = report
            .rules
            .iter()
            .filter(|_| since.is_some())
            .filter_map(|rule| {
                let before = self.sizes.get(&rule.id).copied().unwrap_or(0);
                let bytes = rule.size.saturating_sub(before);
                (bytes >= NOTABLE).then(|| Growth {
                    rule_id: rule.id.clone(),
                    name: rule.name.clone(),
                    bytes,
                })
            })
            .collect();
        growth.sort_by_key(|entry| std::cmp::Reverse(entry.bytes));
        if since.is_none() {
            self.at = now;
            self.sizes = report
                .rules
                .iter()
                .map(|rule| (rule.id.clone(), rule.size))
                .collect();
            let _ = write_json(FILE, self);
        }
        (growth, since)
    }

    fn valid_since(&self, now: u64) -> Option<u64> {
        (self.at != 0 && now.checked_sub(self.at)? <= MAX_AGE_MS).then_some(self.at)
    }

    /// After a clean the old sizes say nothing useful; the next scan starts over.
    pub fn forget(&mut self) {
        self.at = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_or_future_baselines_do_not_produce_growth() {
        let mut baseline = Baseline::default();
        assert_eq!(baseline.valid_since(1), None);
        baseline.at = 2;
        assert_eq!(baseline.valid_since(1), None);
        assert_eq!(baseline.valid_since(2 + MAX_AGE_MS), Some(2));
        assert_eq!(baseline.valid_since(3 + MAX_AGE_MS), None);
    }
}
