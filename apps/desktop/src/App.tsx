import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import * as api from "./lib/api";
import { plural } from "./lib/format";
import type { Lane } from "./lib/lanes";
import {
  checkState,
  defaultSelection,
  itemKey,
  keep,
  prune,
  rowsFor,
  selectedIn,
  toggle,
  toSelections,
} from "./lib/selection";
import type { Choices, DiskInfo, Mode, Progress, Scanned, Settings } from "./lib/types";
import { AdviceRow } from "./components/AdviceRow";
import { type Choice, ChoiceContext } from "./components/ChoiceMenu";
import { ConfirmDialog } from "./components/ConfirmDialog";
import { DiskMap } from "./components/DiskMap";
import { type Cleaning, type CleanResult, Footer } from "./components/Footer";
import { EXPAND_EVENT, Group } from "./components/Group";
import { Icon } from "./components/Icon";
import { Overview } from "./components/Overview";
import { Row, SelectionContext } from "./components/Row";
import { SettingsPanel } from "./components/SettingsPanel";

/** Results older than this are refreshed when the window comes forward. */
const FRESH_MS = 2 * 60 * 1000;
const NOTHING: ReadonlySet<string> = new Set();
const NO_CHOICES: Choices = { always: {}, never: {}, folders: {} };

export function App() {
  const [disk, setDisk] = useState<DiskInfo | null>(null);
  const [scanned, setScanned] = useState<Scanned | null>(null);
  const [selected, setSelected] = useState<Set<string>>(new Set());
  const [scanning, setScanning] = useState(false);
  const [progress, setProgress] = useState<Progress | null>(null);
  const [cleaning, setCleaning] = useState<Cleaning | null>(null);
  /** Paths removed by the clean in progress, so rows leave as they go. */
  const [gone, setGone] = useState<ReadonlySet<string>>(NOTHING);
  const [result, setResult] = useState<CleanResult | null>(null);
  const [confirming, setConfirming] = useState(false);
  const [settings, setSettings] = useState<Settings | null>(null);
  const [choices, setChoices] = useState<Choices>(NO_CHOICES);
  const [panel, setPanel] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [warnings, setWarnings] = useState<string[]>([]);
  const [view, setView] = useState<"clean" | "map">("clean");
  const [mapRevision, setMapRevision] = useState(0);

  /** The user changed the selection, so a new scan must not reset it. */
  const touched = useRef(false);
  const busy = useRef(false);
  const pendingScan = useRef(false);
  const choicePending = useRef(false);
  const scannedAt = useRef(0);
  const groups = useRef<Partial<Record<Lane, HTMLElement | null>>>({});

  const adopt = useCallback((next: Scanned, choice?: Choice) => {
    if (next.at < scannedAt.current) return;
    setConfirming(false);
    if (next.at !== scannedAt.current || choice?.list === "never") {
      setMapRevision((revision) => revision + 1);
    }
    scannedAt.current = next.at;
    setScanned(next);
    setGone(NOTHING);
    setSelected((current) => {
      const selected = touched.current ? keep(current, next.report) : defaultSelection(next.report);
      if (choice?.list === "always") {
        for (const key of keep(new Set(choice.itemKeys), next.report)) selected.add(key);
      } else if (choice) {
        for (const key of choice.itemKeys) selected.delete(key);
      }
      return selected;
    });
  }, []);

  const rescan = useCallback(async function scanAgain(queue = false) {
    if (busy.current) {
      if (queue) pendingScan.current = true;
      return;
    }
    pendingScan.current = false;
    busy.current = true;
    setConfirming(false);
    setMapRevision((revision) => revision + 1);
    setScanning(true);
    setProgress(null);
    setError(null);
    try {
      adopt(await api.scan(setProgress));
      setDisk(await api.getDiskInfo());
    } catch (cause) {
      setError(String(cause));
    } finally {
      busy.current = false;
      setScanning(false);
      if (pendingScan.current) void scanAgain();
    }
  }, [adopt]);

  /** Picks up work done elsewhere: the menu bar or the background watch. */
  const sync = useCallback(async () => {
    try {
      const [info, last] = await Promise.all([api.getDiskInfo(), api.lastScan()]);
      setDisk(info);
      if (busy.current) return;
      if (last && last.at > scannedAt.current) adopt(last);
      if (!last || Date.now() - last.at > FRESH_MS) void rescan();
    } catch (cause) {
      setError(String(cause));
    }
  }, [adopt, rescan]);

  useEffect(() => {
    void sync();
    api.getSettings().then(setSettings, () => {});
    api.getChoices().then(setChoices, () => {});
    api.getRuleWarnings().then(setWarnings, () => {});
    const stop = api.onStateChanged(() => void sync());
    const onFocus = () => void sync();
    window.addEventListener("focus", onFocus);
    return () => {
      void stop.then((unlisten) => unlisten());
      window.removeEventListener("focus", onFocus);
    };
  }, [sync]);

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (!event.metaKey && !event.ctrlKey) return;
      if (event.key === "r") {
        event.preventDefault();
        void rescan();
      }
      if (event.key === ",") {
        event.preventDefault();
        setPanel((open) => !open);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [rescan]);

  const report = useMemo(
    () => (scanned && gone.size > 0 ? prune(scanned.report, gone) : (scanned?.report ?? null)),
    [scanned, gone],
  );
  const safeRows = useMemo(() => (report ? rowsFor(report, "safe") : []), [report]);
  const reviewRows = useMemo(() => (report ? rowsFor(report, "caution") : []), [report]);
  const safeKeys = useMemo(() => safeRows.flatMap((row) => row.idleKeys), [safeRows]);
  const reviewKeys = useMemo(() => reviewRows.flatMap((row) => row.idleKeys), [reviewRows]);
  const advice = report?.advice ?? [];
  const growth = useMemo(
    () => new Map((scanned?.growth ?? []).map((entry) => [entry.ruleId, entry.bytes])),
    [scanned],
  );

  const safe = selectedIn(safeRows, selected);
  const review = selectedIn(reviewRows, selected);
  const count = safe.count + review.count;
  const size = safe.size + review.size;
  const mode: Mode = settings?.mode ?? "delete";
  const working = cleaning !== null;
  const locked = working || scanning;

  const onToggle = useCallback((keys: string[]) => {
    if (busy.current || keys.length === 0) return;
    touched.current = true;
    setResult(null);
    setSelected((current) => toggle(current, keys));
  }, []);

  /** Remembers a decision and shows its effect at once, without a new scan. */
  const choose = useCallback(
    async (choice: Choice) => {
      if (choicePending.current) return;
      choicePending.current = true;
      const { key, label, list } = choice;
      const next: Choices = {
        always: { ...choices.always },
        never: { ...choices.never },
        folders: { ...choices.folders },
      };
      // Tracking and preservation can change which rule owns an overlapping path.
      const tracking = list === "folders" || key in choices.folders;
      const preservation = list === "never" || key in choices.never;
      delete next.always[key];
      delete next.never[key];
      delete next.folders[key];
      if (list) next[list][key] = label;
      setResult(null);
      try {
        const updated = await api.setChoices(next);
        setChoices(next);
        if (updated && !busy.current) adopt(updated, choice);
        if (tracking) api.getRuleWarnings().then(setWarnings, () => {});
        if (tracking || preservation || busy.current) void rescan(true);
      } catch (cause) {
        setError(String(cause));
      } finally {
        choicePending.current = false;
      }
    },
    [choices, adopt, rescan],
  );
  const choiceApi = useMemo(() => ({ choices, choose }), [choices, choose]);

  const saveSettings = (next: Settings) => {
    const before = settings;
    setSettings(next);
    api.setSettings(next).then(setSettings, (cause) => {
      setSettings(before);
      setError(String(cause));
    });
  };

  async function runClean() {
    if (!report || busy.current || choicePending.current) return;
    const selections = toSelections(report, selected);
    const sizes = new Map<string, number>();
    const names = new Map<string, string>();
    const activePaths: string[] = [];
    for (const rule of report.rules)
      for (const target of rule.targets)
        for (const item of target.items) {
          sizes.set(item.path, item.size);
          names.set(item.path, rule.name);
          if (item.recent && selected.has(itemKey(rule.id, target.id, item.path))) {
            activePaths.push(item.path);
          }
        }
    const total = selections.reduce((sum, selection) => sum + selection.paths.length, 0);
    setConfirming(false);
    if (total === 0) return;
    setResult(null);
    setError(null);
    setCleaning({ done: 0, total, name: "" });
    busy.current = true;

    // Progress can arrive hundreds of times a second; draw it once per frame.
    const removed = new Set<string>();
    let latest: Cleaning | null = null;
    let frame = 0;
    const flush = () => {
      frame = 0;
      setGone(new Set(removed));
      if (latest) setCleaning(latest);
    };
    try {
      const outcomes = await api.clean(selections, activePaths, mode, (step) => {
        if (step.removed) removed.add(step.path);
        latest = { done: step.done, total: step.total, name: names.get(step.path) ?? "" };
        frame ||= requestAnimationFrame(flush);
      });
      const ok = outcomes.filter((outcome) => !outcome.error);
      cancelAnimationFrame(frame);
      setGone(new Set(ok.map((outcome) => outcome.path)));
      const bytes = (list: typeof ok) =>
        list.reduce((sum, outcome) => sum + (sizes.get(outcome.path) ?? 0), 0);
      setResult({
        deleted: bytes(ok.filter((outcome) => !outcome.trashed)),
        trashed: bytes(ok.filter((outcome) => outcome.trashed)),
        failures: outcomes.filter((outcome) => outcome.error),
      });
      setDisk(await api.getDiskInfo());
    } catch (cause) {
      setError(String(cause));
    } finally {
      cancelAnimationFrame(frame);
      busy.current = false;
      setCleaning(null);
    }
    // Confirms what is left; the result stays on screen meanwhile.
    void rescan();
  }

  const free = disk?.free ?? 0;
  const threshold = settings?.alert ? settings.thresholdGb * 1e9 : null;
  const usage = {
    total: disk?.total ?? 0,
    free,
    safe: { size: safeRows.reduce((sum, row) => sum + row.target.size, 0), selected: safe.size },
    review: {
      size: reviewRows.reduce((sum, row) => sum + row.target.size, 0),
      selected: review.size,
    },
    action: advice.reduce((sum, entry) => sum + entry.size, 0),
    threshold,
  };
  const empty = report !== null && safeRows.length + reviewRows.length + advice.length === 0;
  const scanPercent = progress && progress.total ? (progress.done / progress.total) * 100 : 4;

  return (
    <div className="app">
      <header className="top" data-tauri-drag-region>
        <div className="titlebar" data-tauri-drag-region>
          <span className="wordmark" data-tauri-drag-region>
            nospace
          </span>
          <div className="tools">
            <div className="segmented compact" role="tablist" aria-label="View">
              {(["clean", "map"] as const).map((name) => (
                <button
                  key={name}
                  role="tab"
                  aria-selected={view === name}
                  className={view === name ? "on" : ""}
                  onClick={() => setView(name)}
                >
                  {name === "clean" ? "Clean" : "Disk map"}
                </button>
              ))}
            </div>
            <button
              className={`icon-button ${scanning ? "spinning" : ""}`}
              title="Scan again (⌘R)"
              aria-label="Scan again"
              disabled={scanning || working}
              onClick={() => void rescan()}
            >
              <Icon name="refresh" />
            </button>
            <button
              className={`icon-button ${panel ? "active" : ""}`}
              title="Settings (⌘,)"
              aria-label="Settings"
              onClick={() => setPanel(!panel)}
            >
              <Icon name="sliders" />
            </button>
          </div>
        </div>
        <Overview
          usage={usage}
          scannedAt={scanned?.at ?? null}
          scanning={scanning}
          low={threshold !== null && disk !== null && free < threshold}
          hasAdvice={advice.length > 0}
          onJump={(lane) => {
            setView("clean");
            window.dispatchEvent(new CustomEvent(EXPAND_EVENT, { detail: lane }));
            requestAnimationFrame(() => groups.current[lane]?.scrollIntoView({ behavior: "smooth" }));
          }}
        />
        {scanning && <i className="scan-line" style={{ width: `${scanPercent}%` }} />}
      </header>

      <DiskMap
        visible={view === "map"}
        suspended={locked}
        revision={mapRevision}
        report={report}
        disk={disk}
        tracked={choices.folders}
        onTrack={(key, label, on) =>
          void choose({ key, label, list: on ? "folders" : null, itemKeys: [] })
        }
        onReview={(keys) => {
          if (busy.current || !report) return;
          touched.current = true;
          setResult(null);
          setSelected((current) => new Set([...current, ...keep(new Set(keys), report)]));
          setView("clean");
        }}
        onTrashed={() => void rescan(true)}
      />
      <main className={`list ${working ? "working" : ""}`} hidden={view !== "clean"}>
        {error && (
          <p className="notice error" role="alert">
            {error}
          </p>
        )}
        {warnings.length > 0 && (
          <details className="notice">
            <summary>{plural(warnings.length, "custom rule")} skipped</summary>
            {warnings.map((warning) => (
              <p key={warning}>{warning}</p>
            ))}
          </details>
        )}
        {!report && !error && (
          <div className="blank">
            <p className="blank-title">Looking for space</p>
            <p>
              {progress
                ? `${progress.done} of ${progress.total} checked · ${progress.rule}`
                : "Reading caches, downloads and leftovers. Nothing is removed."}
            </p>
          </div>
        )}
        {empty && (
          <div className="blank">
            <p className="blank-title">Nothing to clean</p>
            <p>No caches or leftovers worth removing right now.</p>
          </div>
        )}
        <ChoiceContext.Provider value={choiceApi}>
        <SelectionContext.Provider value={selected}>
          {safeRows.length > 0 && (
            <Group
              lane="safe"
              size={usage.safe.size}
              count={safeRows.length}
              picked={safe.count}
              ref={(node) => void (groups.current.safe = node)}
              check={{
                state: checkState(selected, safeKeys),
                disabled: locked || safeKeys.length === 0,
                onToggle: () => onToggle(safeKeys),
              }}
            >
              {safeRows.map((row) => (
                <Row
                  key={`${row.rule.id}/${row.target.id}`}
                  row={row}
                  state={checkState(selected, row.idleKeys)}
                  growth={growth.get(row.rule.id) ?? 0}
                  disabled={locked}
                  onToggle={onToggle}
                />
              ))}
            </Group>
          )}
          {reviewRows.length > 0 && (
            <Group
              lane="review"
              size={usage.review.size}
              count={reviewRows.length}
              picked={review.count}
              ref={(node) => void (groups.current.review = node)}
              check={{
                state: checkState(selected, reviewKeys),
                disabled: locked || reviewKeys.length === 0,
                onToggle: () => onToggle(reviewKeys),
              }}
            >
              {reviewRows.map((row) => (
                <Row
                  key={`${row.rule.id}/${row.target.id}`}
                  row={row}
                  state={checkState(selected, row.idleKeys)}
                  growth={growth.get(row.rule.id) ?? 0}
                  disabled={locked}
                  onToggle={onToggle}
                />
              ))}
            </Group>
          )}
        </SelectionContext.Provider>
        </ChoiceContext.Provider>
        {advice.length > 0 && (
          <Group
            lane="action"
            size={usage.action}
            count={advice.length}
            ref={(node) => void (groups.current.action = node)}
          >
            {advice.map((entry) => (
              <AdviceRow key={entry.id} advice={entry} />
            ))}
          </Group>
        )}
      </main>

      {view === "clean" && <Footer
        count={count}
        size={size}
        cleaning={cleaning}
        result={result}
        disabled={locked}
        onClean={() => setConfirming(true)}
      />}

      {panel && settings && (
        <SettingsPanel
          settings={settings}
          choices={choices}
          onChange={saveSettings}
          onForget={(key) => void choose({ key, label: "", list: null, itemKeys: [] })}
          onClose={() => setPanel(false)}
        />
      )}
      {confirming && (
        <ConfirmDialog
          parts={[
            { label: "Safe to clean", ...safe },
            { label: "Reviewed by you", ...review },
          ]}
          mode={mode}
          onMode={(next) => settings && saveSettings({ ...settings, mode: next })}
          onCancel={() => setConfirming(false)}
          onConfirm={() => void runClean()}
        />
      )}
    </div>
  );
}
