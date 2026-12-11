import type { CSSProperties } from "react";
import { formatSize } from "../lib/format";

export interface Usage {
  total: number;
  free: number;
  safe: { size: number; selected: number };
  review: { size: number; selected: number };
  action: number;
  /** Free space below this is "low"; drawn as a mark on the bar. */
  threshold: number | null;
}

const part = (bytes: number, total: number) =>
  ({ flexGrow: Math.max(0, bytes) / total, flexBasis: bytes > 0 ? 2 : 0 }) as CSSProperties;

/**
 * The whole disk as one bar. Space that is ticked for cleaning is drawn at
 * full strength and the rest of a lane is dimmed, so the bar answers "what do
 * I get back?" as the selection changes.
 */
export function StorageBar({ usage }: { usage: Usage }) {
  const { total, free, safe, review, action, threshold } = usage;
  if (total <= 0) return <div className="bar" />;
  const used = total - free - safe.size - review.size - action;
  const mark = threshold !== null && threshold < total ? (1 - threshold / total) * 100 : null;
  return (
    <div className="bar-wrap">
      <div className="bar" role="img" aria-label={`${formatSize(free)} free of ${formatSize(total)}`}>
        <i className="seg used" style={part(used, total)} />
        <i className="seg action" style={part(action, total)} />
        <i className="seg review dim" style={part(review.size - review.selected, total)} />
        <i className="seg review" style={part(review.selected, total)} />
        <i className="seg safe dim" style={part(safe.size - safe.selected, total)} />
        <i className="seg safe" style={part(safe.selected, total)} />
        <i className="seg free" style={part(free, total)} />
      </div>
      {mark !== null && (
        <i
          className="bar-mark"
          style={{ left: `${mark}%` }}
          title={`Alert level: ${Math.round((threshold ?? 0) / 1e9)} GB free`}
        />
      )}
    </div>
  );
}
