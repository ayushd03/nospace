// Selection is a set of item keys. Everything else is derived from the report.

import type { Report, RuleReport, Safety, Selection, TargetReport } from "./types";

export type Selected = ReadonlySet<string>;
export type CheckState = "all" | "some" | "none";

const SEP = "\u0000";

export const itemKey = (ruleId: string, targetId: string, path: string) =>
  [ruleId, targetId, path].join(SEP);

export const targetKeys = (rule: RuleReport, target: TargetReport) =>
  target.items.map((item) => itemKey(rule.id, target.id, item.path));

/** One selectable line in the results: a single target of a single rule. */
export interface Row {
  rule: RuleReport;
  target: TargetReport;
  keys: string[];
  /** Items not in active use. A section's "select all" ticks only these. */
  idleKeys: string[];
}

/**
 * Rows of one safety level across all rules, largest first. Safety is per
 * item, since the user can mark single items "always clean", so a target can
 * appear in both lanes with different items.
 */
export function rowsFor(report: Report, safety: Safety): Row[] {
  return report.rules
    .flatMap((rule) =>
      rule.targets.flatMap((whole) => {
        const items = whole.items.filter((item) => item.safety === safety);
        if (items.length === 0) return [];
        const target =
          items.length === whole.items.length
            ? whole
            : { ...whole, items, size: items.reduce((sum, item) => sum + item.size, 0) };
        const keys = targetKeys(rule, target);
        const idle = target.items
          .filter((item) => !item.recent)
          .map((item) => itemKey(rule.id, target.id, item.path));
        return [{ rule, target, keys, idleKeys: idle }];
      }),
    )
    .sort((a, b) => b.target.size - a.target.size);
}

/** The key a whole row is remembered by in the user's choices. */
export const rowChoiceKey = (rule: RuleReport, target: TargetReport) => `${rule.id}/${target.id}`;

/** Size and number of the selected items within `rows`. */
export function selectedIn(rows: Row[], selected: Selected): { size: number; count: number } {
  let size = 0;
  let count = 0;
  for (const { rule, target } of rows)
    for (const item of target.items)
      if (selected.has(itemKey(rule.id, target.id, item.path))) {
        size += item.size;
        count += 1;
      }
  return { size, count };
}

/** Items that regenerate on their own, or that the user always cleans, start out selected. */
export function defaultSelection(report: Report): Set<string> {
  const keys = report.rules.flatMap((rule) =>
    rule.targets.flatMap((target) =>
      target.items
        .filter((item) => item.safety === "safe" && !item.recent)
        .map((item) => itemKey(rule.id, target.id, item.path)),
    ),
  );
  return new Set(keys);
}

export function checkState(selected: Selected, keys: string[]): CheckState {
  const count = keys.filter((key) => selected.has(key)).length;
  if (count === 0) return "none";
  return count === keys.length ? "all" : "some";
}

/** Selects all of `keys`, or clears them if they are all selected already. */
export function toggle(selected: Selected, keys: string[]): Set<string> {
  const next = new Set(selected);
  const clear = keys.every((key) => next.has(key));
  for (const key of keys) {
    if (clear) next.delete(key);
    else next.add(key);
  }
  return next;
}

export function toSelections(report: Report, selected: Selected): Selection[] {
  return report.rules.flatMap((rule) =>
    rule.targets
      .map((target) => ({
        ruleId: rule.id,
        targetId: target.id,
        paths: target.items
          .map((item) => item.path)
          .filter((path) => selected.has(itemKey(rule.id, target.id, path))),
      }))
      .filter((selection) => selection.paths.length > 0),
  );
}

/** Only idle selections carry over to a new report. */
export function keep(selected: Selected, report: Report): Set<string> {
  const present = new Set(
    report.rules.flatMap((rule) =>
      rule.targets.flatMap((target) =>
        target.items
          .filter((item) => !item.recent)
          .map((item) => itemKey(rule.id, target.id, item.path)),
      ),
    ),
  );
  return new Set([...selected].filter((key) => present.has(key)));
}

/** The report without the given paths, with sizes recomputed. */
export function prune(report: Report, gone: ReadonlySet<string>): Report {
  const rules = report.rules
    .map((rule) => {
      const targets = rule.targets
        .map((target) => {
          const items = target.items.filter((item) => !gone.has(item.path));
          return { ...target, items, size: items.reduce((sum, item) => sum + item.size, 0) };
        })
        .filter((target) => target.items.length > 0);
      return { ...rule, targets, size: targets.reduce((sum, target) => sum + target.size, 0) };
    })
    .filter((rule) => rule.targets.length > 0);
  return { ...report, rules, size: rules.reduce((sum, rule) => sum + rule.size, 0) };
}
