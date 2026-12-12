import { createContext, memo, useContext, useState } from "react";
import * as api from "../lib/api";
import { ago, formatSize, plural, splitPath } from "../lib/format";
import {
  type CheckState,
  itemKey,
  rowChoiceKey,
  type Row as RowData,
  type Selected,
} from "../lib/selection";
import { useNow } from "../lib/useNow";
import { Check } from "./Check";
import { ChoiceMenu } from "./ChoiceMenu";
import { Glyph, Icon } from "./Icon";

/** Only open rows read the full selection, so ticking a box redraws little. */
export const SelectionContext = createContext<Selected>(new Set());

const MAX_ITEMS = 100;

interface Props {
  row: RowData;
  state: CheckState;
  /** Bytes this rule grew recently, if notable. */
  growth: number;
  disabled: boolean;
  onToggle: (keys: string[]) => void;
}

export const Row = memo(function Row({ row, state, growth, disabled, onToggle }: Props) {
  const [open, setOpen] = useState(false);
  const { rule, target, keys, idleKeys } = row;
  const active = keys.length - idleKeys.length;
  return (
    <li className={`row ${open ? "open" : ""}`}>
      <div className="row-head" onClick={() => setOpen(!open)}>
        <Check
          state={state}
          label={`${rule.name}, ${target.name}`}
          disabled={disabled || idleKeys.length === 0}
          onToggle={() => onToggle(idleKeys)}
        />
        <span className="glyph">
          <Glyph id={rule.id} category={rule.category} />
        </span>
        <span className="row-text">
          <span className="row-name">{rule.name}</span>
          <span className="row-what">{target.name}</span>
        </span>
        {active > 0 && (
          <span className="active-count" title="Worked on recently. Never ticked for you">
            {active} active
          </span>
        )}
        {growth > 0 && (
          <span className="grew" title="Growth since the earlier scan">
            <Icon name="up" size={11} />
            {formatSize(growth)}
          </span>
        )}
        <span className="row-size">{formatSize(target.size)}</span>
        <ChoiceMenu
          choiceKey={rowChoiceKey(rule, target)}
          label={`${rule.name} · ${target.name}`}
          itemKeys={keys}
          safe={target.items.every((item) => item.safety === "safe")}
          canAlwaysClean={idleKeys.length > 0}
          disabled={disabled}
        />
        <button className="twist" aria-expanded={open} aria-label="Show locations">
          <Icon name="chevron" size={12} />
        </button>
      </div>
      {open && <Items row={row} disabled={disabled} onToggle={onToggle} />}
    </li>
  );
});

function Items({ row, disabled, onToggle }: Pick<Props, "row" | "disabled" | "onToggle">) {
  const selected = useContext(SelectionContext);
  const now = useNow();
  const [limit, setLimit] = useState(MAX_ITEMS);
  const { rule, target } = row;
  const hidden = target.items.length - limit;
  return (
    <div className="items">
      <p className="impact">{target.impact}</p>
      <ul>
        {target.items.slice(0, limit).map((item) => {
          const key = itemKey(rule.id, target.id, item.path);
          const [folder, name] = splitPath(item.path);
          return (
            <li key={item.path}>
              <Check
                state={selected.has(key) ? "all" : "none"}
                label={item.path}
                disabled={disabled}
                onToggle={() => onToggle([key])}
              />
              <span className="item-path" title={item.path}>
                <span className="item-name">{name}</span>
                <span className="item-folder">{folder}</span>
              </span>
              {item.recent ? (
                <span className="item-age active" title="Worked on recently. Never ticked for you">
                  active · {item.modified ? ago(item.modified, now) : "now"}
                </span>
              ) : (
                item.modified && <span className="item-age">{ago(item.modified, now)}</span>
              )}
              <span className="item-size">{formatSize(item.size)}</span>
              <ChoiceMenu
                choiceKey={item.path}
                label={`${rule.name} · ${name}`}
                itemKeys={[key]}
                safe={item.safety === "safe"}
                canAlwaysClean={!item.recent}
                disabled={disabled}
              />
              <button
                className="icon-button small"
                title="Show in folder"
                aria-label={`Show ${name} in the file manager`}
                onClick={() => void api.reveal(item.path)}
              >
                <Icon name="reveal" size={14} />
              </button>
            </li>
          );
        })}
      </ul>
      {hidden > 0 && (
        <button className="link more" onClick={() => setLimit(limit + MAX_ITEMS)}>
          Show {plural(Math.min(hidden, MAX_ITEMS), "more location")}
        </button>
      )}
    </div>
  );
}
