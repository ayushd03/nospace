import { type MouseEvent, useEffect, useMemo, useRef, useState } from "react";
import * as api from "../lib/api";
import { ago, formatSize, splitPath } from "../lib/format";
import { itemKey } from "../lib/selection";
import type { Breakdown, DiskInfo, Entry, Report } from "../lib/types";
import { useNow } from "../lib/useNow";
import { Icon } from "./Icon";

const PAGE_SIZE = 100;
const CACHE_SIZE = 6;
const EMPTY: Entry[] = [];
/** On macOS, scan results name /tmp and /var; the map sees their real place. */
const MAC = navigator.userAgent.includes("Mac");
const WINDOWS = navigator.userAgent.includes("Windows");
const real = (path: string) => {
  if (MAC) return path.replace(/^\/(tmp|var)(?=\/|$)/, "/private/$1");
  if (WINDOWS) return path.replaceAll("\\", "/").toLowerCase();
  return path;
};

interface Props {
  /** Measures nothing until the map is first shown. */
  visible: boolean;
  suspended: boolean;
  revision: number;
  report: Report | null;
  disk: DiskInfo | null;
  /** Tracked folders, keyed by path. */
  tracked: Record<string, string>;
  onTrack: (path: string, label: string, on: boolean) => void;
  /** Ticks these items in the clean list and shows it. */
  onReview: (keys: string[]) => void;
  onTrashed: () => void;
}

interface Cleanable {
  keys: string[];
  size: number;
  safe: boolean;
}

function findCleanable(entries: Entry[], report: Report | null): Map<string, Cleanable> {
  const chips = new Map<string, Cleanable>();
  if (entries.length === 0 || !report) return chips;
  const paths = new Set(entries.map((entry) => real(entry.path)));
  for (const rule of report.rules) {
    for (const target of rule.targets) {
      for (const item of target.items) {
        if (item.recent) continue;
        for (let path = real(item.path); path; path = path.slice(0, Math.max(0, path.lastIndexOf("/")))) {
          if (!paths.has(path)) continue;
          const chip = chips.get(path) ?? { keys: [], size: 0, safe: true };
          chip.keys.push(itemKey(rule.id, target.id, item.path));
          chip.size += item.size;
          chip.safe &&= item.safety === "safe";
          chips.set(path, chip);
          break;
        }
      }
    }
  }
  return chips;
}

type Measurement = { data: Breakdown; error?: never } | { error: string; data?: never };
const short = (path: string) => splitPath(path).join("");
const stop = (action: () => void) => (event: MouseEvent) => {
  event.stopPropagation();
  action();
};

/**
 * Where the space on the disk goes, one folder at a time. Each folder shows
 * what nospace already offers inside it, and can be tracked or trashed.
 */
export function DiskMap({
  visible, suspended, revision, report, disk, tracked, onTrack, onReview, onTrashed,
}: Props) {
  const now = useNow();
  const [trail, setTrail] = useState<string[]>([]);
  const cache = useRef(new Map<string, Measurement>());
  const pending = useRef(new Map<string, Promise<Breakdown>>());
  const activeView = useRef<string | null>(null);
  const [partial, setPartial] = useState<{ request: string; entries: Entry[] } | null>(null);
  const [measured, setMeasured] = useState<{ request: string; result: Measurement } | null>(null);
  const [refresh, setRefresh] = useState(0);
  const [limit, setLimit] = useState(PAGE_SIZE);
  const [confirm, setConfirm] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [trashing, setTrashing] = useState(false);
  const dir = trail.at(-1) ?? null;
  const request = JSON.stringify([revision, refresh, dir]);
  const measurement = !suspended && !trashing && measured?.request === request ? measured.result : null;
  const roots = !measurement && !suspended && !trashing && partial?.request === request ? partial.entries : EMPTY;
  const entries = visible ? (measurement?.data?.entries ?? roots) : EMPTY;

  useEffect(() => {
    if (!visible || suspended || trashing) return;
    const cached = cache.current.get(request);
    if (cached) {
      setMeasured({ request, result: cached });
      return;
    }
    activeView.current = request;
    let current = true;
    const finish = (result: Measurement) => {
      if (!current) return;
      const first = cache.current.keys().next().value;
      if (cache.current.size >= CACHE_SIZE && first) cache.current.delete(first);
      cache.current.set(request, result);
      setMeasured({ request, result });
    };
    let task = pending.current.get(request);
    if (!task) {
      const active = pending.current;
      const entries: Entry[] = [];
      let frame = 0;
      task = api.breakdown(dir, (entry) => {
        if (!active.has(request)) return;
        entries.push(entry);
        if (activeView.current !== request || frame) return;
        frame = requestAnimationFrame(() => {
          frame = 0;
          if (activeView.current === request) {
            setPartial({ request, entries: [...entries].sort((left, right) => right.size - left.size) });
          }
        });
      }).finally(() => {
        cancelAnimationFrame(frame);
        active.delete(request);
      });
      active.set(request, task);
    }
    void task.then(
      (data) => finish({ data }),
      (cause) => finish({ error: String(cause) }),
    );
    return () => {
      current = false;
      activeView.current = null;
    };
  }, [dir, request, suspended, trashing, visible]);

  const cleanable = useMemo(() => findCleanable(entries, report), [entries, report]);
  const total = useMemo(() => entries.reduce((sum, entry) => sum + entry.size, 0), [entries]);
  const go = (next: string[]) => {
    setTrail(next);
    setLimit(PAGE_SIZE);
    setConfirm(null);
  };

  async function moveToTrash(entry: Entry) {
    setConfirm(null);
    setTrashing(true);
    try {
      await api.trash(entry.path);
      setRefresh((value) => value + 1);
      setNotice(`Moved ${short(entry.path)} to the Trash. Empty the Trash to recover space.`);
      onTrashed();
    } catch (cause) {
      setNotice(`Could not move ${short(entry.path)} to the Trash: ${cause}`);
    } finally {
      setTrashing(false);
    }
  }

  // System usage includes everything the map could not account for.
  const hidden = dir === null && measurement?.data && disk ? Math.max(0, disk.total - disk.free - total) : 0;
  const largest = Math.max(entries[0]?.size ?? 0, hidden, 1);

  if (!visible) return null;

  return (
    <main className="list map">
      <nav className="crumbs" aria-label="Folder">
        <button onClick={() => go([])} disabled={trail.length === 0}>
          Whole disk
        </button>
        {trail.map((path, at) => (
          <span key={path} className="crumb">
            <Icon name="chevron" size={10} />
            <button onClick={() => go(trail.slice(0, at + 1))} disabled={at === trail.length - 1}>
              {at === 0 ? path : splitPath(path)[1]}
            </button>
          </span>
        ))}
        <span className="crumbs-status">
          {measurement?.data ? formatSize(total) : !measurement ? `Measuring… ${entries.length ? formatSize(total) : ""}` : null}
        </span>
        <button
          className="icon-button small"
          title="Measure again"
          aria-label="Measure again"
          disabled={!measurement}
          onClick={() => setRefresh((value) => value + 1)}
        >
          <Icon name="refresh" size={14} />
        </button>
      </nav>
      {notice && (
        <p className="notice" role="status">
          {notice}
        </p>
      )}
      {measurement?.error && (
        <p className="notice error" role="alert">Could not measure this folder. {measurement.error}</p>
      )}
      {measurement?.data?.incomplete && (
        <p className="notice" role="status">Some locations are unreadable or on another volume. Sizes are incomplete.</p>
      )}
      {measurement?.data && !measurement.data.incomplete && entries.length === 0 && (
        <div className="blank">
          <p className="blank-title">Nothing to show</p>
          <p>This folder is empty on this volume.</p>
        </div>
      )}
      <ul className="rows">
        {entries.slice(0, limit).map((entry) => {
          const name = dir === null ? entry.path : splitPath(entry.path)[1];
          const offer = cleanable.get(real(entry.path));
          const isTracked = tracked[entry.path] !== undefined;
          const open = () => entry.isDir && go([...trail, entry.path]);
          return (
            <li key={entry.path} className="row map-row" onMouseLeave={() => setConfirm(null)}>
              <div className={`row-head ${entry.isDir ? "" : "leaf"}`} onClick={open}>
                <span className="glyph">
                  <Icon name={entry.isDir ? "project" : "file"} />
                </span>
                <span className="row-text">
                  <span className="row-name">{name}</span>
                  {entry.modified && <span className="row-what">{ago(entry.modified, now)}</span>}
                </span>
                {offer && offer.size > 0 && (
                  <button
                    className={`chip ${offer.safe ? "safe" : ""}`}
                    title="Tick inactive items in the clean list"
                    onClick={stop(() => onReview(offer.keys))}
                  >
                    {formatSize(offer.size)} to clean
                  </button>
                )}
                {entry.trackable && (
                  <button
                    className={`icon-button small ${isTracked ? "on" : ""}`}
                    title={
                      isTracked
                        ? "Stop tracking"
                        : "Track: offer what is inside after every scan, such as renders"
                    }
                    aria-label={`${isTracked ? "Stop tracking" : "Track"} ${name}`}
                    aria-pressed={isTracked}
                    onClick={stop(() => onTrack(entry.path, short(entry.path), !isTracked))}
                  >
                    <Icon name="pin" size={14} />
                  </button>
                )}
                <button
                  className="icon-button small"
                  title="Show in folder"
                  aria-label={`Show ${name} in the file manager`}
                  onClick={stop(() => void api.reveal(entry.path))}
                >
                  <Icon name="reveal" size={14} />
                </button>
                {entry.deletable &&
                  (confirm === entry.path ? (
                    <button
                      className="button small danger"
                      onClick={stop(() => void moveToTrash(entry))}
                    >
                      Move to Trash
                    </button>
                  ) : (
                    <button
                      className="icon-button small"
                      title="Move to Trash"
                      aria-label={`Move ${name} to the Trash`}
                      onClick={stop(() => setConfirm(entry.path))}
                    >
                      <Icon name="trash" size={14} />
                    </button>
                  ))}
                <span className="map-bar" aria-hidden="true">
                  <i style={{ width: `${(entry.size / largest) * 100}%` }} />
                </span>
                <span className="row-size">{formatSize(entry.size)}</span>
                {entry.isDir ? (
                  <button className="twist" aria-label={`Open ${name}`} onClick={stop(open)}>
                    <Icon name="chevron" size={12} />
                  </button>
                ) : (
                  <span className="twist" />
                )}
              </div>
            </li>
          );
        })}
        {hidden > 0 && (
          <li className="row map-row">
            <div className="row-head leaf">
              <span className="glyph">
                <Icon name="lock" />
              </span>
              <span className="row-text">
                <span className="row-name">{MAC ? "macOS" : "System"} and hidden places</span>
                <span className="row-what">
                  The system, a downloaded update, swap, and folders kept from apps without Full Disk
                  Access
                </span>
              </span>
              <span className="map-bar" aria-hidden="true">
                <i style={{ width: `${(hidden / largest) * 100}%` }} />
              </span>
              <span className="row-size">{formatSize(hidden)}</span>
              <span className="twist" />
            </div>
          </li>
        )}
      </ul>
      {entries.length > limit && (
        <button className="link more" onClick={() => setLimit(limit + PAGE_SIZE)}>
          Show {Math.min(PAGE_SIZE, entries.length - limit)} more
        </button>
      )}
    </main>
  );
}
