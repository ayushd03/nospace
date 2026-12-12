import { useEffect, type ReactNode } from "react";
import type { ChoiceList, Choices, Settings } from "../lib/types";
import { Icon } from "./Icon";

interface Props {
  settings: Settings;
  choices: Choices;
  onChange: (settings: Settings) => void;
  /** Drops a remembered decision. */
  onForget: (key: string) => void;
  onClose: () => void;
}

const LISTS: { list: ChoiceList; title: string }[] = [
  { list: "always", title: "Always clean" },
  { list: "never", title: "Never clean" },
  { list: "folders", title: "Tracked folders" },
];

/** Preferences, as a panel that drops from the toolbar. Changes apply at once. */
export function SettingsPanel({ settings, choices, onChange, onForget, onClose }: Props) {
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => event.key === "Escape" && onClose();
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onClose]);

  const set = (patch: Partial<Settings>) => onChange({ ...settings, ...patch });
  return (
    <>
      <div className="panel-catch" onClick={onClose} />
      <div className="panel" role="dialog" aria-label="Settings">
        <h3>Watch</h3>
        <Toggle
          label="Alert me when space runs low"
          note="Also when it drops by 5 GB within 10 minutes."
          on={settings.alert}
          onChange={(alert) => set({ alert })}
        />
        <label className={`field ${settings.alert ? "" : "off"}`}>
          <span>Alert below</span>
          <span className="number">
            <input
              type="number"
              min={1}
              max={10000}
              value={settings.thresholdGb}
              disabled={!settings.alert}
              onChange={(event) => {
                const thresholdGb = Math.round(Number(event.target.value));
                if (thresholdGb >= 1) set({ thresholdGb });
              }}
            />
            GB free
          </span>
        </label>
        <Toggle
          label="Clean safe items automatically"
          note="When space is low, without asking. Includes items you marked Always clean."
          on={settings.autoClean}
          disabled={!settings.alert}
          onChange={(autoClean) => set({ autoClean })}
        />
        <h3>App</h3>
        <Toggle
          label="Keep watching from the menu bar"
          note="Closing the window leaves nospace running."
          on={settings.keepRunning}
          onChange={(keepRunning) => set({ keepRunning })}
        />
        <Toggle
          label="Open at login"
          on={settings.launchAtLogin}
          onChange={(launchAtLogin) => set({ launchAtLogin })}
        />
        <div className="field">
          <span>Remove by</span>
          <div className="segmented compact" role="radiogroup" aria-label="How to remove">
            <button
              role="radio"
              aria-checked={settings.mode === "delete"}
              className={settings.mode === "delete" ? "on" : ""}
              onClick={() => set({ mode: "delete" })}
            >
              Deleting
            </button>
            <button
              role="radio"
              aria-checked={settings.mode === "trash"}
              className={settings.mode === "trash" ? "on" : ""}
              onClick={() => set({ mode: "trash" })}
            >
              Trash
            </button>
          </div>
        </div>
        <h3>Your choices</h3>
        {LISTS.every(({ list }) => Object.keys(choices[list]).length === 0) ? (
          <p className="choices-hint">
            Use <Icon name="more" size={12} /> on any row to always or never clean it, or{" "}
            <Icon name="pin" size={12} /> in the disk map to track a folder.
          </p>
        ) : (
          LISTS.map(({ list, title }) => {
            const entries = Object.entries(choices[list]);
            if (entries.length === 0) return null;
            return (
              <div className="choices" key={list}>
                <p className="choices-title">{title}</p>
                <ul>
                  {entries.map(([key, label]) => (
                    <li key={key}>
                      <span title={key}>{label || key}</span>
                      <button
                        className="icon-button small"
                        aria-label={`Forget ${label || key}`}
                        title="Forget"
                        onClick={() => onForget(key)}
                      >
                        <Icon name="close" size={12} />
                      </button>
                    </li>
                  ))}
                </ul>
              </div>
            );
          })
        )}
      </div>
    </>
  );
}

interface ToggleProps {
  label: string;
  note?: ReactNode;
  on: boolean;
  disabled?: boolean;
  onChange: (on: boolean) => void;
}

function Toggle({ label, note, on, disabled, onChange }: ToggleProps) {
  return (
    <button
      className={`toggle ${disabled ? "off" : ""}`}
      role="switch"
      aria-checked={on}
      disabled={disabled}
      onClick={() => onChange(!on)}
    >
      <span className="toggle-text">
        {label}
        {note && <small>{note}</small>}
      </span>
      <i className="switch" />
    </button>
  );
}
