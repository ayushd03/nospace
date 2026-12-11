import { useState } from "react";
import { formatSize, plural, splitPath } from "../lib/format";
import type { Outcome } from "../lib/types";
import { Icon } from "./Icon";

export interface Cleaning {
  done: number;
  total: number;
  /** The tool whose files were removed last. */
  name: string;
}

export interface CleanResult {
  /** Bytes deleted outright. */
  freed: number;
  /** Bytes moved to the Trash, which free up when it is emptied. */
  trashed: number;
  failures: Outcome[];
}

interface Props {
  count: number;
  size: number;
  cleaning: Cleaning | null;
  result: CleanResult | null;
  onClean: () => void;
}

/** The bar at the bottom: what is selected, the one main action, and how it went. */
export function Footer({ count, size, cleaning, result, onClean }: Props) {
  const [showFailures, setShowFailures] = useState(false);
  if (cleaning) {
    const percent = cleaning.total ? (cleaning.done / cleaning.total) * 100 : 0;
    return (
      <footer className="footer">
        <i className="footer-progress" style={{ width: `${percent}%` }} />
        <p className="footer-text" aria-live="polite">
          <strong>Cleaning</strong>
          {cleaning.done} of {plural(cleaning.total, "location")}
          {cleaning.name && ` · ${cleaning.name}`}
        </p>
        <button className="button primary" disabled>
          Cleaning
        </button>
      </footer>
    );
  }
  const failures = result?.failures ?? [];
  return (
    <footer className="footer">
      {result ? (
        <p className="footer-text" aria-live="polite">
          <span className="done-mark">
            <Icon name="check" size={12} />
          </span>
          <strong>{summary(result)}</strong>
          {failures.length > 0 && (
            <button className="link" onClick={() => setShowFailures(!showFailures)}>
              {plural(failures.length, "item")} could not be removed
            </button>
          )}
        </p>
      ) : (
        <p className="footer-text">
          {count > 0 ? (
            <>
              <strong>{formatSize(size)} selected</strong>
              {plural(count, "location")}
            </>
          ) : (
            "Nothing selected"
          )}
        </p>
      )}
      {showFailures && failures.length > 0 && (
        <ul className="failures">
          {failures.map((failure) => (
            <li key={failure.path}>
              <span title={failure.path}>{splitPath(failure.path).join("")}</span>
              <em>{failure.error}</em>
            </li>
          ))}
        </ul>
      )}
      <button className="button primary" disabled={count === 0} onClick={onClean}>
        {count > 0 ? `Clean ${formatSize(size)}` : "Clean"}
      </button>
    </footer>
  );
}

function summary({ freed, trashed }: CleanResult): string {
  if (trashed === 0) return `Freed ${formatSize(freed)}`;
  if (freed === 0) return `Moved ${formatSize(trashed)} to the Trash`;
  return `Freed ${formatSize(freed)} · ${formatSize(trashed)} moved to the Trash`;
}
