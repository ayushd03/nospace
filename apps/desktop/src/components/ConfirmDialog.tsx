import { useEffect } from "react";
import { formatSize, plural } from "../lib/format";
import type { Mode } from "../lib/types";

export interface ConfirmPart {
  label: string;
  size: number;
  count: number;
}

interface Props {
  parts: ConfirmPart[];
  mode: Mode;
  onMode: (mode: Mode) => void;
  onCancel: () => void;
  onConfirm: () => void;
}

const MODES: { mode: Mode; label: string; hint: string }[] = [
  { mode: "delete", label: "Delete", hint: "Permanently removes eligible items. Personal files go to the Trash." },
  { mode: "trash", label: "Move to Trash", hint: "Empty the Trash to recover space. Existing Trash items and Git worktrees are deleted." },
];

/** The one confirmation before anything is removed. */
export function ConfirmDialog({ parts, mode, onMode, onCancel, onConfirm }: Props) {
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") onCancel();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onCancel]);

  const shown = parts.filter((part) => part.count > 0);
  const total = shown.reduce((sum, part) => sum + part.size, 0);
  return (
    <div className="scrim" onClick={onCancel}>
      <div
        className="dialog"
        role="alertdialog"
        aria-modal="true"
        aria-labelledby="confirm-title"
        onClick={(event) => event.stopPropagation()}
      >
        <h2 id="confirm-title">Remove {formatSize(total)}?</h2>
        <ul className="parts">
          {shown.map((part) => (
            <li key={part.label}>
              <span>{part.label}</span>
              <span className="parts-count">{plural(part.count, "location")}</span>
              <span className="parts-size">{formatSize(part.size)}</span>
            </li>
          ))}
        </ul>
        <div className="segmented" role="radiogroup" aria-label="How to remove">
          {MODES.map((option) => (
            <button
              key={option.mode}
              role="radio"
              aria-checked={mode === option.mode}
              className={mode === option.mode ? "on" : ""}
              onClick={() => onMode(option.mode)}
            >
              {option.label}
            </button>
          ))}
        </div>
        <p className="hint">{MODES.find((option) => option.mode === mode)?.hint}</p>
        <div className="dialog-actions">
          <button className="button" autoFocus onClick={onCancel}>
            Cancel
          </button>
          <button className="button primary" onClick={onConfirm}>
            {mode === "delete" ? "Delete" : "Move to Trash"}
          </button>
        </div>
      </div>
    </div>
  );
}
