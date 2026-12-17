import { Children, type ReactNode, type Ref, useState } from "react";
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
  ref?: Ref<HTMLElement>;
  children: ReactNode;
}

const STORE = "nospace.collapsed";

function readCollapsed(lane: Lane): boolean {
  try {
    return (JSON.parse(localStorage.getItem(STORE) ?? "{}") as Record<string, boolean>)[lane] === true;
  } catch {
    return false;
  }
}

function writeCollapsed(lane: Lane, value: boolean) {
  try {
    const all = JSON.parse(localStorage.getItem(STORE) ?? "{}") as Record<string, boolean>;
    all[lane] = value;
    localStorage.setItem(STORE, JSON.stringify(all));
  } catch {
    // Remembering the fold is a convenience only.
  }
}

/** One lane of the list: a sticky, collapsible heading and its rows. */
export function Group({ lane, size, check, ref, children }: Props) {
  const { label, note } = LANES[lane];
  const [collapsed, setCollapsed] = useState(() => readCollapsed(lane));
  const count = Children.count(children);
  const flip = () => {
    writeCollapsed(lane, !collapsed);
    setCollapsed(!collapsed);
  };
  return (
    <section className={`group ${lane} ${collapsed ? "collapsed" : ""}`} ref={ref}>
      <header className="group-head">
        {check ? <Check label={`All of ${label}`} {...check} /> : <span className="check-gap" />}
        <button className="group-toggle" aria-expanded={!collapsed} onClick={flip}>
          <span className="group-twist">
            <Icon name="chevron" size={12} />
          </span>
          <h2>{label}</h2>
          <span className="group-count">{count}</span>
          <span className="group-note">{note}</span>
          <span className="group-size">
            {lane === "action" && size === 0 ? "Size varies" : formatSize(size)}
          </span>
        </button>
      </header>
      {!collapsed && <ul className="rows">{children}</ul>}
    </section>
  );
}
