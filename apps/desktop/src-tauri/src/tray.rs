//! The menu bar item: free space at a glance and the quick actions.

use crate::{monitor, show_window, Core};
use nospace_core::{disk_info, Safety};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use tauri::image::Image;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Emitter, Manager, Wry};

const ID: &str = "main";

pub fn create(app: &AppHandle) -> tauri::Result<()> {
    let summary = summary(app);
    let menu = build(app, &summary)?;
    TrayIconBuilder::with_id(ID)
        .icon_templated(Image::from_bytes(include_bytes!("../icons/tray.png"))?)
        .tooltip("nospace")
        .menu(&menu)
        .show_menu_on_left_click(true)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "clean" => monitor::quick_clean(app),
            "scan" if app.state::<Arc<Core>>().ensure_choices().is_ok() => {
                let app = app.clone();
                std::thread::spawn(move || {
                    crate::run_scan(&app, false);
                    let _ = app.emit("state-changed", ());
                });
            }
            "open" => show_window(app),
            "quit" => app.exit(0),
            _ => {}
        })
        .build(app)?;
    if summary.title.is_none() {
        *crate::lock(&app.state::<Arc<Core>>().tray_text) = summary.text;
    }
    Ok(())
}

/// Brings the menu and title in line with the current state. The menu is only
/// replaced when its text changes, so it does not flicker while open.
pub fn refresh(app: &AppHandle) {
    let Some(tray) = app.tray_by_id(ID) else {
        return;
    };
    let summary = summary(app);
    let core = app.state::<Arc<Core>>();
    if *crate::lock(&core.tray_text) == summary.text {
        return;
    }
    let Ok(menu) = build(app, &summary) else {
        return;
    };
    if tray.set_menu(Some(menu)).is_ok() && tray.set_title(summary.title.as_deref()).is_ok() {
        *crate::lock(&core.tray_text) = summary.text;
    }
}

struct Summary {
    /// Everything the menu says, used to detect changes.
    text: String,
    /// Shown next to the icon, only while space is low.
    title: Option<String>,
    status: String,
    clean: String,
    warning: Option<String>,
    can_clean: bool,
    cleaning: bool,
}

fn summary(app: &AppHandle) -> Summary {
    let core = app.state::<Arc<Core>>();
    let settings = core.settings();
    let disk = disk_info(&core.env.home).ok();
    let safe = crate::lock(&core.latest)
        .as_ref()
        .map_or(0, |scanned| scanned.report.size_of(Safety::Safe));
    let cleaning = core.cleaning.load(Ordering::SeqCst);
    let low = settings.alert && disk.is_some_and(|disk| disk.free < settings.threshold());

    let status = disk.map_or("nospace".to_string(), |disk| {
        format!("{} free of {}", size(disk.free), size(disk.total))
    });
    let clean = if cleaning {
        "Cleaning...".to_string()
    } else if safe > 0 {
        format!("Clean Safe Items ({})", size(safe))
    } else {
        "Nothing Safe to Clean".to_string()
    };
    let warning = low.then(|| format!("Below your {} GB alert level", settings.threshold_gb));

    Summary {
        text: format!("{status}|{clean}|{warning:?}"),
        title: disk.filter(|_| low).map(|disk| size(disk.free)),
        status,
        clean,
        warning,
        can_clean: safe > 0 && !cleaning,
        cleaning,
    }
}

fn build(app: &AppHandle, summary: &Summary) -> tauri::Result<Menu<Wry>> {
    let menu = Menu::new(app)?;
    let none = None::<&str>;
    menu.append(&MenuItem::with_id(
        app,
        "status",
        &summary.status,
        false,
        none,
    )?)?;
    if let Some(warning) = &summary.warning {
        menu.append(&MenuItem::with_id(app, "low", warning, false, none)?)?;
    }
    menu.append(&PredefinedMenuItem::separator(app)?)?;
    menu.append(&MenuItem::with_id(
        app,
        "clean",
        &summary.clean,
        summary.can_clean,
        none,
    )?)?;
    menu.append(&MenuItem::with_id(
        app,
        "scan",
        "Scan Now",
        !summary.cleaning,
        none,
    )?)?;
    menu.append(&MenuItem::with_id(app, "open", "Open nospace", true, none)?)?;
    menu.append(&PredefinedMenuItem::separator(app)?)?;
    menu.append(&MenuItem::with_id(app, "quit", "Quit nospace", true, none)?)?;

    Ok(menu)
}

/// Decimal units, as the operating system shows them.
pub fn size(bytes: u64) -> String {
    let bytes = bytes as f64;
    if bytes >= 1e9 {
        format!("{:.1} GB", bytes / 1e9)
    } else if bytes >= 1e6 {
        format!("{:.0} MB", bytes / 1e6)
    } else {
        format!("{:.0} KB", bytes / 1e3)
    }
}
