import { type ReactNode, type Ref, useEffect, useState } from "react";
import { formatSize } from "../lib/format";
import { LANES, type Lane } from "../lib/lanes";
import type { CheckState } from "../lib/selection";
import { Check } from "./Check";
import { Icon } from "./Icon";

interface Props {
  lane: Lane;
  size: number;
  /** Omitted for lanes that cannot be ticked. */
  check?: { state: CheckState; disabled: boolean; onToggle: () => void };
  /** Rows in this lane. */
  count: number;
  /** Locations ticked in this lane, shown while it is folded. */
  picked?: number;
  ref?: Ref<HTMLElement>;
  children: ReactNode;
}

const STORE = "nospace.collapsed";

/** Event that unfolds a lane, e.g. when the overview jumps to it. */
export const EXPAND_EVENT = "nospace:expand";

function readAll(): Record<string, boolean> {
  try {
    const parsed: unknown = JSON.parse(localStorage.getItem(STORE) ?? "{}");
    return parsed && typeof parsed === "object" && !Array.isArray(parsed)
      ? (parsed as Record<string, boolean>)
      : {};
  } catch {
    return {};
  }
}

function readCollapsed(lane: Lane): boolean {
  return readAll()[lane] === true;
}

function writeCollapsed(lane: Lane, value: boolean) {
  try {
    const all = readAll();
    all[lane] = value;
    localStorage.setItem(STORE, JSON.stringify(all));
  } catch {
    // Remembering the fold is a convenience only.
  }
}

/** One lane of the list: a sticky, collapsible heading and its rows. */
export function Group({ lane, size, check, count, picked = 0, ref, children }: Props) {
  const { label, note } = LANES[lane];
  const [collapsed, setCollapsed] = useState(() => readCollapsed(lane));
  useEffect(() => {
    const onExpand = (event: Event) => {
      if ((event as CustomEvent<Lane>).detail !== lane) return;
      writeCollapsed(lane, false);
      setCollapsed(false);
    };
    window.addEventListener(EXPAND_EVENT, onExpand);
    return () => window.removeEventListener(EXPAND_EVENT, onExpand);
  }, [lane]);
  const flip = () => {
    writeCollapsed(lane, !collapsed);
    setCollapsed(!collapsed);
  };
  return (
    <section className={`group ${lane} ${collapsed ? "collapsed" : ""}`} ref={ref}>
      <header className="group-head">
        {check ? <Check label={`All of ${label}`} {...check} /> : <span className="check-gap" />}
        <h2 className="group-title">
          <button
            className="group-toggle"
            aria-expanded={!collapsed}
            aria-controls={`rows-${lane}`}
            onClick={flip}
          >
            <span className="group-twist">
              <Icon name="chevron" size={12} />
            </span>
            <span className="group-label">{label}</span>
            <span className="group-count">{count}</span>
            <span className="group-note">
              {collapsed && picked > 0 ? `${picked} ticked` : note}
            </span>
            <span className="group-size">
              {lane === "action" && size === 0 ? "Size varies" : formatSize(size)}
            </span>
          </button>
        </h2>
      </header>
      {!collapsed && <ul className="rows" id={`rows-${lane}`}>{children}</ul>}
    </section>
  );
}
