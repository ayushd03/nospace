//! Watches free space in the background and speaks up when it matters:
//! when it crosses the user's alert level, and when it is falling fast.
//! Reading free space costs one system call, so the watch itself is cheap;
//! a scan only runs when there is something to say or the last one is old.

use crate::{lock, now_ms, run_scan, tray, Core, Scanned};
use nospace_core::{disk_info, DiskInfo, Safety};
use std::collections::VecDeque;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_notification::NotificationExt;

const TICK: Duration = Duration::from_secs(30);
/// Lets the window's own first scan finish before the watch starts.
const WARM_UP: Duration = Duration::from_secs(20);
const RESCAN_AFTER_MS: u64 = 60 * 60 * 1000;
/// "Falling fast" means this much lost within this window.
const RAPID_DROP: u64 = 5_000_000_000;
const RAPID_WINDOW: Duration = Duration::from_secs(10 * 60);
const RAPID_QUIET: Duration = Duration::from_secs(30 * 60);

pub fn spawn(app: AppHandle) {
    thread::spawn(move || {
        thread::sleep(WARM_UP);
        let mut watch = Watch::default();
        loop {
            watch.tick(&app);
            thread::sleep(TICK);
        }
    });
}

#[derive(Default)]
struct Watch {
    /// Set once the low-space alert has fired; cleared when space recovers.
    alerted: bool,
    samples: VecDeque<(Instant, u64)>,
    last_rapid: Option<Instant>,
}

impl Watch {
    fn record(&mut self, now: Instant, free: u64) -> u64 {
        self.samples.push_back((now, free));
        while self
            .samples
            .front()
            .is_some_and(|(at, _)| now.duration_since(*at) > RAPID_WINDOW)
        {
            self.samples.pop_front();
        }
        let peak = self.samples.iter().map(|(_, value)| *value).max();
        peak.unwrap_or(free).saturating_sub(free)
    }

    fn tick(&mut self, app: &AppHandle) {
        let core = Arc::clone(&app.state::<Arc<Core>>());
        if core.ensure_choices().is_err() {
            return;
        }
        let Ok(disk) = disk_info(&core.env.home) else {
            return;
        };
        let settings = core.settings();
        let threshold = settings.threshold();
        let now = Instant::now();

        let dropped = self.record(now, disk.free);

        let newly_low = settings.alert && disk.free < threshold && !self.alerted;
        let rapid = settings.alert
            && dropped >= RAPID_DROP
            && self.last_rapid.is_none_or(|at| at.elapsed() > RAPID_QUIET);
        let stale = crate::lock(&core.latest)
            .as_ref()
            .is_none_or(|scanned| now_ms().saturating_sub(scanned.at) > RESCAN_AFTER_MS);

        if (newly_low || rapid || stale) && !core.cleaning.load(Ordering::SeqCst) {
            self.alerted |= newly_low;
            if rapid {
                self.last_rapid = Some(now);
                self.samples.clear();
            }
            if newly_low && settings.auto_clean {
                start_clean(app, true);
            } else {
                let scanned = run_scan(app, false);
                let _ = app.emit("state-changed", ());
                if newly_low {
                    notify_low(app, disk, &scanned);
                } else if rapid {
                    notify_rapid(app, dropped, &scanned);
                }
            }
        }
        // A margin, so hovering around the level does not alert repeatedly.
        if !settings.alert || disk.free > threshold + threshold / 10 {
            self.alerted = false;
        }
        tray::refresh(app);
    }
}

fn notify_low(app: &AppHandle, disk: DiskInfo, scanned: &Scanned) {
    let safe = scanned.report.size_of(Safety::Safe);
    let body = if safe > 0 {
        format!(
            "{} can be cleaned safely. Choose Clean Safe Items in the menu bar.",
            tray::size(safe)
        )
    } else {
        "Nothing is safe to clean automatically. Open nospace to review larger items.".to_string()
    };
    notify(
        app,
        &format!("Low on space: {} free", tray::size(disk.free)),
        &body,
    );
}

fn notify_rapid(app: &AppHandle, dropped: u64, scanned: &Scanned) {
    let mut body = format!("{} gone in the last 10 minutes.", tray::size(dropped));
    if let Some(top) = scanned.growth.first() {
        body.push_str(&format!(" {} grew by {}.", top.name, tray::size(top.bytes)));
    }
    notify(app, "Free space is falling fast", &body);
}

/// Scans, removes everything in the safe lane, and reports the result. Used
/// by the menu bar action and by automatic cleaning. Only the safe lane: those
/// are caches their tools rebuild, which is why no confirmation is needed.
pub fn quick_clean(app: &AppHandle) {
    start_clean(app, false);
}

fn start_clean(app: &AppHandle, automatic: bool) {
    let app = app.clone();
    thread::spawn(move || {
        let core = Arc::clone(&app.state::<Arc<Core>>());
        if core.ensure_choices().is_err() || core.cleaning.swap(true, Ordering::SeqCst) {
            return;
        }
        tray::refresh(&app);
        let scanned = run_scan(&app, false);
        let settings = core.settings();
        if automatic {
            let low = disk_info(&core.env.home).ok().filter(|disk| {
                settings.alert && settings.auto_clean && disk.free < settings.threshold()
            });
            if low.is_none() || scanned.report.size_of(Safety::Safe) == 0 {
                if let Some(disk) = low {
                    notify_low(&app, disk, &scanned);
                }
                core.cleaning.store(false, Ordering::SeqCst);
                let _ = app.emit("state-changed", ());
                tray::refresh(&app);
                return;
            }
        }
        let outcomes = {
            let _one_at_a_time = lock(&core.scanning);
            let outcomes = nospace_core::clean_bulk(
                &core.registry(),
                &core.env.refreshed(),
                &scanned.report.selections(Safety::Safe),
                core.settings().mode,
                Safety::Safe,
                &|_| {},
            );
            core.forget_baseline();
            outcomes
        };
        let failed = outcomes.iter().filter(|o| o.error.is_some()).count();
        let trashed = outcomes.iter().filter(|o| o.trashed).count();
        let deleted = outcomes.len() - failed - trashed;
        run_scan(&app, false);
        core.cleaning.store(false, Ordering::SeqCst);

        let free = disk_info(&core.env.home).map_or(String::new(), |disk| {
            format!("{} free now.", tray::size(disk.free))
        });
        let title = match (deleted, trashed) {
            (0, 0) => "No items removed".into(),
            (0, n) => format!("Moved {n} to the Trash"),
            (n, 0) => format!("Deleted {n}"),
            (n, m) => format!("Deleted {n} and moved {m} to the Trash"),
        };
        let body = match failed {
            0 => free,
            1 => format!("{free} 1 item could not be removed."),
            n => format!("{free} {n} items could not be removed."),
        };
        notify(&app, &title, body.trim());
        let _ = app.emit("state-changed", ());
        tray::refresh(&app);
    });
}

fn notify(app: &AppHandle, title: &str, body: &str) {
    let sent = app.notification().builder().title(title).body(body).show();
    if let Err(error) = sent {
        eprintln!("nospace: could not show a notification: {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rapid_drop_uses_the_peak_inside_the_window() {
        let mut watch = Watch::default();
        let start = Instant::now();
        assert_eq!(watch.record(start, RAPID_DROP), 0);
        assert_eq!(watch.record(start + TICK, 2 * RAPID_DROP), 0);
        assert_eq!(watch.record(start + 2 * TICK, RAPID_DROP), RAPID_DROP);
        assert_eq!(watch.record(start + RAPID_WINDOW + 2 * TICK, RAPID_DROP), 0);
    }
}
