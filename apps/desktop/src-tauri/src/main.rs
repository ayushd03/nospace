//! Desktop shell: exposes the core's scan and clean to the web UI, and keeps
//! watch from the menu bar. No cleanup logic lives here.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod history;
mod monitor;
mod settings;
mod tray;

use history::{Baseline, Growth};
use nospace_core::map::{self, Breakdown};
use nospace_core::{Choices, DiskInfo, Env, Mode, Outcome, Registry, Report, Selection};
use serde::Serialize;
use settings::Settings;
use std::collections::HashSet;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager, State, WindowEvent};
use tauri_plugin_autostart::{MacosLauncher, ManagerExt};

/// Started at login with this flag, the app stays in the menu bar.
const BACKGROUND_FLAG: &str = "--background";

pub struct Core {
    /// Built-in and user rule files. Use `registry()`, which adds tracked folders.
    rules: Registry,
    pub env: Env,
    settings: Mutex<Settings>,
    choices: Mutex<Choices>,
    choices_error: Option<String>,
    latest: Mutex<Option<Scanned>>,
    /// The latest report before the user's choices were applied, so a new
    /// choice takes effect without scanning again.
    raw: Mutex<Option<Report>>,
    baseline: Mutex<Baseline>,
    /// One scan at a time; a second caller waits and then scans again.
    scanning: Mutex<()>,
    /// True while the menu bar's quick clean runs.
    pub cleaning: AtomicBool,
    /// What the menu bar currently shows.
    pub tray_text: Mutex<String>,
}

/// A report plus what the shell knows about it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Scanned {
    pub report: Report,
    /// Unix time in milliseconds.
    pub at: u64,
    /// Rules that grew since `growth_since`, largest first.
    pub growth: Vec<Growth>,
    pub growth_since: Option<u64>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl Core {
    fn ensure_choices(&self) -> Result<(), String> {
        match &self.choices_error {
            Some(error) => Err(error.clone()),
            None => Ok(()),
        }
    }

    pub fn settings(&self) -> Settings {
        lock(&self.settings).clone()
    }

    pub fn latest(&self) -> Option<Scanned> {
        lock(&self.latest).clone()
    }

    /// The rules plus the folders the user tracks, as they are right now.
    pub fn registry(&self) -> Registry {
        self.rules.with_folders(&self.env, &lock(&self.choices))
    }

    pub fn forget_baseline(&self) {
        lock(&self.baseline).forget();
    }
}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis() as u64)
}

/// Scans, remembers the result for the menu bar and the next window, and
/// returns it. Read-only.
pub fn run_scan(app: &AppHandle, with_progress: bool) -> Scanned {
    let core = Arc::clone(&app.state::<Arc<Core>>());
    let scanned = {
        let _one_at_a_time = lock(&core.scanning);
        // Full Disk Access may have been granted since the last scan.
        let env = core.env.refreshed();
        let raw = nospace_core::scan(&core.registry(), &env, &|progress| {
            if with_progress {
                let _ = app.emit("scan-progress", progress);
            }
        });
        let mut report = raw.clone();
        report.apply(&lock(&core.choices));
        *lock(&core.raw) = Some(raw);
        let at = now_ms();
        let (growth, growth_since) = lock(&core.baseline).compare(&report, at);
        let scanned = Scanned {
            report,
            at,
            growth,
            growth_since,
        };
        *lock(&core.latest) = Some(scanned.clone());
        scanned
    };
    tray::refresh(app);
    scanned
}

pub fn show_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

type Shared<'a> = State<'a, Arc<Core>>;

#[tauri::command]
fn disk_info(core: Shared<'_>) -> Result<DiskInfo, String> {
    nospace_core::disk_info(&core.env.home).map_err(|e| e.to_string())
}

#[tauri::command]
fn rule_warnings(core: Shared<'_>) -> Vec<String> {
    core.registry().warnings
}

/// The most recent scan, if there is one, so the window can open instantly.
#[tauri::command]
fn last_scan(core: Shared<'_>) -> Option<Scanned> {
    core.latest()
}

#[tauri::command]
async fn scan(app: AppHandle) -> Result<Scanned, String> {
    app.state::<Arc<Core>>().ensure_choices()?;
    tauri::async_runtime::spawn_blocking(move || run_scan(&app, true))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn clean(
    app: AppHandle,
    core: Shared<'_>,
    selections: Vec<Selection>,
    active_paths: HashSet<PathBuf>,
    mode: Mode,
) -> Result<Vec<Outcome>, String> {
    core.ensure_choices()?;
    let core = Arc::clone(&core);
    tauri::async_runtime::spawn_blocking(move || {
        let _one_at_a_time = lock(&core.scanning);
        let outcomes = nospace_core::clean_reviewed(
            &core.registry(),
            &core.env.refreshed(),
            &selections,
            &active_paths,
            mode,
            &|progress| {
                let _ = app.emit("clean-progress", progress);
            },
        );
        core.forget_baseline();
        outcomes
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
fn get_choices(core: Shared<'_>) -> Choices {
    lock(&core.choices).clone()
}

/// Saves the user's choices and returns the latest scan with them applied.
#[tauri::command]
async fn set_choices(
    app: AppHandle,
    core: Shared<'_>,
    choices: Choices,
) -> Result<Option<Scanned>, String> {
    core.ensure_choices()?;
    let core = Arc::clone(&core);
    tauri::async_runtime::spawn_blocking(move || {
        let scanned = {
            let _one_at_a_time = lock(&core.scanning);
            choices
                .save()
                .map_err(|e| format!("could not save your choice: {e}"))?;
            *lock(&core.choices) = choices.clone();
            let raw = lock(&core.raw).clone();
            lock(&core.latest)
                .as_mut()
                .zip(raw)
                .map(|(latest, mut report)| {
                    report.apply(&choices);
                    latest.report = report;
                    latest.clone()
                })
        };
        tray::refresh(&app);
        Ok(scanned)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn get_settings(app: AppHandle, core: Shared<'_>) -> Settings {
    let mut settings = core.settings();
    // The login item can be removed in System Settings, so ask the system.
    settings.launch_at_login = app.autolaunch().is_enabled().unwrap_or(false);
    settings
}

#[tauri::command]
fn set_settings(app: AppHandle, core: Shared<'_>, settings: Settings) -> Result<Settings, String> {
    let login = app.autolaunch();
    if settings.launch_at_login != login.is_enabled().unwrap_or(false) {
        let changed = if settings.launch_at_login {
            login.enable()
        } else {
            login.disable()
        };
        changed.map_err(|e| format!("could not change the login item: {e}"))?;
    }
    settings.save().map_err(|e| e.to_string())?;
    *lock(&core.settings) = settings.clone();
    tray::refresh(&app);
    Ok(settings)
}

/// What is inside `path`, or the top of the disk when there is no path,
/// measured largest first. Read-only.
#[tauri::command]
async fn breakdown(
    core: Shared<'_>,
    path: Option<PathBuf>,
    on_root: tauri::ipc::Channel<map::Entry>,
) -> Result<Breakdown, String> {
    let core = Arc::clone(&core);
    tauri::async_runtime::spawn_blocking(move || {
        map::breakdown_with_progress(&core.registry(), &core.env, path.as_deref(), &|entry| {
            let _ = on_root.send(entry.clone());
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Moves one path from the disk map to the trash. The core refuses anything
/// outside the places cleaning may touch.
#[tauri::command]
async fn trash(core: Shared<'_>, path: PathBuf) -> Result<(), String> {
    core.ensure_choices()?;
    let core = Arc::clone(&core);
    tauri::async_runtime::spawn_blocking(move || {
        let _one_at_a_time = lock(&core.scanning);
        nospace_core::trash(&core.registry(), &core.env, &path)?;
        core.forget_baseline();
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Shows a path in the system file manager. Read-only.
#[tauri::command]
fn reveal(path: PathBuf) -> Result<(), String> {
    if !path.is_absolute() {
        return Err("not an absolute path".into());
    }
    let mut command = if cfg!(target_os = "macos") {
        let mut command = Command::new("open");
        command.arg("-R").arg(&path);
        command
    } else if cfg!(windows) {
        let mut command = Command::new("explorer");
        command.arg(format!("/select,{}", path.display()));
        command
    } else {
        let mut command = Command::new("xdg-open");
        command.arg(path.parent().unwrap_or(&path));
        command
    };
    command.spawn().map(|_| ()).map_err(|e| e.to_string())
}

/// Opens a System Settings pane named by an advice entry. Nothing else.
#[tauri::command]
fn open_settings(link: String) -> Result<(), String> {
    if !cfg!(target_os = "macos") || !link.starts_with("x-apple.systempreferences:") {
        return Err("unsupported link".into());
    }
    Command::new("open")
        .arg(link)
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

fn main() {
    let (choices, choices_error) = match Choices::load() {
        Ok(choices) => (choices, None),
        Err(error) => (
            Choices::default(),
            Some(format!(
                "Cleanup paused: could not read your choices. Repair the file and restart nospace. {error}"
            )),
        ),
    };
    let core = Arc::new(Core {
        rules: Registry::load().expect("built-in rules are validated by tests"),
        env: Env::current().expect("home folder not found"),
        settings: Mutex::new(Settings::load()),
        choices: Mutex::new(choices),
        choices_error,
        latest: Mutex::new(None),
        raw: Mutex::new(None),
        baseline: Mutex::new(Baseline::load()),
        scanning: Mutex::new(()),
        cleaning: AtomicBool::new(false),
        tray_text: Mutex::new(String::new()),
    });
    tauri::Builder::default()
        // Must come first: a second launch only brings the window forward.
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            show_window(app)
        }))
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            Some(vec![BACKGROUND_FLAG]),
        ))
        .manage(core)
        .invoke_handler(tauri::generate_handler![
            disk_info,
            rule_warnings,
            last_scan,
            scan,
            clean,
            get_choices,
            set_choices,
            get_settings,
            set_settings,
            reveal,
            open_settings,
            breakdown,
            trash
        ])
        .setup(|app| {
            let handle = app.handle().clone();
            tray::create(&handle)?;
            monitor::spawn(handle.clone());
            if !std::env::args().any(|arg| arg == BACKGROUND_FLAG) {
                show_window(&handle);
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                if window.state::<Arc<Core>>().settings().keep_running {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .build(tauri::generate_context!())
        .expect("failed to start nospace")
        .run(|_app, _event| {
            // Clicking the Dock icon while the window is hidden.
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Reopen { .. } = _event {
                show_window(_app);
            }
        });
}
