import { ago, formatSize, splitSize } from "../lib/format";
import type { Lane } from "../lib/lanes";
import { useNow } from "../lib/useNow";
import { StorageBar, unclassifiedSpace, type Usage } from "./StorageBar";

interface Props {
  usage: Usage;
  /** When the results on screen were measured; null before the first scan. */
  scannedAt: number | null;
  scanning: boolean;
  hasAdvice: boolean;
  /** Free space is under the alert level. */
  low: boolean;
  onJump: (lane: Lane) => void;
}

/** The top of the window: measured free space and what is selected. */
export function Overview({ usage, scannedAt, scanning, hasAdvice, low, onJump }: Props) {
  const now = useNow();
  const [value, unit] = splitSize(usage.free);
  const selected = usage.safe.selected + usage.review.selected;
  const used = unclassifiedSpace(usage);
  const status = scanning ? "scanning" : scannedAt ? `scanned ${ago(scannedAt, now)}` : "";
  return (
    <section className="overview" data-tauri-drag-region>
      <div className="figures" data-tauri-drag-region>
        <div>
          <p className="free">
            <strong>{value}</strong> {unit} free
          </p>
          <p className="sub">
            of {formatSize(usage.total)}
            {status && ` · ${status}`}
            {low && usage.threshold !== null && (
              <span className="low">
                {" "}
                · below your {Math.round(usage.threshold / 1e9)} GB alert level
              </span>
            )}
          </p>
        </div>
        <div className={`after ${selected > 0 ? "shown" : ""}`} aria-hidden={selected === 0}>
          <span className="after-label">Selected</span>
          <span className="after-value">{formatSize(selected)}</span>
        </div>
      </div>
      <StorageBar usage={usage} />
      <div className="legend">
        <span className="key used">In use {formatSize(used)}</span>
        {hasAdvice && (
          <button className="key action" onClick={() => onJump("action")}>
            Needs you{usage.action > 0 ? ` ${formatSize(usage.action)}` : ""}
          </button>
        )}
        {usage.review.size > 0 && (
          <button className="key review" onClick={() => onJump("review")}>
            Review {formatSize(usage.review.size)}
          </button>
        )}
        {usage.safe.size > 0 && (
          <button className="key safe" onClick={() => onJump("safe")}>
            Safe {formatSize(usage.safe.size)}
          </button>
        )}
        <span className="key free">Free {formatSize(usage.free)}</span>
      </div>
    </section>
  );
}
