import type { ReactNode, Ref } from "react";
import { formatSize } from "../lib/format";
import { LANES, type Lane } from "../lib/lanes";
import type { CheckState } from "../lib/selection";
import { Check } from "./Check";

interface Props {
  lane: Lane;
  size: number;
  /** Omitted for lanes that cannot be ticked. */
  check?: { state: CheckState; disabled: boolean; onToggle: () => void };
  ref?: Ref<HTMLElement>;
  children: ReactNode;
}

/** One lane of the list: a sticky heading and its rows. */
export function Group({ lane, size, check, ref, children }: Props) {
  const { label, note } = LANES[lane];
  return (
    <section className={`group ${lane}`} ref={ref}>
      <header className="group-head">
        {check ? <Check label={`All of ${label}`} {...check} /> : <span className="check-gap" />}
        <h2>{label}</h2>
        <span className="group-note">{note}</span>
        <span className="group-size">{lane === "action" && size === 0 ? "Size varies" : formatSize(size)}</span>
      </header>
      <ul className="rows">{children}</ul>
    </section>
  );
}
