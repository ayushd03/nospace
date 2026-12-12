// The only module that talks to the Rust side.

import { Channel, invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type {
  Choices,
  Breakdown,
  CleanProgress,
  DiskInfo,
  Entry,
  Mode,
  Outcome,
  Progress,
  Scanned,
  Selection,
  Settings,
} from "./types";

export const getDiskInfo = () => invoke<DiskInfo>("disk_info");

export const getRuleWarnings = () => invoke<string[]>("rule_warnings");

/** The most recent scan the app holds, so the window can open without waiting. */
export const lastScan = () => invoke<Scanned | null>("last_scan");

export async function scan(onProgress: (progress: Progress) => void): Promise<Scanned> {
  const stop = await listen<Progress>("scan-progress", (event) => onProgress(event.payload));
  try {
    return await invoke<Scanned>("scan");
  } finally {
    stop();
  }
}

export async function clean(
  selections: Selection[],
  activePaths: string[],
  mode: Mode,
  onProgress: (progress: CleanProgress) => void,
): Promise<Outcome[]> {
  const stop = await listen<CleanProgress>("clean-progress", (event) => onProgress(event.payload));
  try {
    return await invoke<Outcome[]>("clean", { selections, activePaths, mode });
  } finally {
    stop();
  }
}

/** Fires when the menu bar or the background watch scanned or cleaned. */
export const onStateChanged = (handler: () => void) => listen("state-changed", handler);

export const getChoices = () => invoke<Choices>("get_choices");

/** Saves the choices and returns the latest scan with them applied. */
export const setChoices = (choices: Choices) =>
  invoke<Scanned | null>("set_choices", { choices });

export const getSettings = () => invoke<Settings>("get_settings");

export const setSettings = (settings: Settings) => invoke<Settings>("set_settings", { settings });

/** Shows a path in the system file manager. */
export const reveal = (path: string) => invoke<void>("reveal", { path });

/** Opens the System Settings pane an advice entry points to. */
export const openSettings = (link: string) => invoke<void>("open_settings", { link });

/** Measures the contents of a folder, or the top of the disk for `null`. */
export function breakdown(path: string | null, update: (entry: Entry) => void) {
  const onRoot = new Channel<Entry>();
  onRoot.onmessage = update;
  return invoke<Breakdown>("breakdown", { path, onRoot });
}

/** Moves one path from the disk map to the Trash. */
export const trash = (path: string) => invoke<void>("trash", { path });
