import { createContext, useContext, useEffect, useRef, useState, type KeyboardEvent } from "react";
import type { ChoiceList, Choices } from "../lib/types";
import { Icon } from "./Icon";

/** A request to remember (or forget) a decision about a row or one location. */
export interface Choice {
  /** An item's path, or `rule/target` for a whole row. */
  key: string;
  /** How settings lists it. */
  label: string;
  /** `null` forgets the key. */
  list: ChoiceList | null;
  /** Selection keys of the items affected, so they can be ticked at once. */
  itemKeys: string[];
}

interface ChoiceApi {
  choices: Choices;
  choose: (choice: Choice) => void;
}

export const ChoiceContext = createContext<ChoiceApi>({
  choices: { always: {}, never: {}, folders: {} },
  choose: () => {},
});

interface Props {
  choiceKey: string;
  label: string;
  itemKeys: string[];
  /** Already in the safe lane on its own, so "always clean" adds nothing. */
  safe: boolean;
  canAlwaysClean: boolean;
  disabled?: boolean;
}

interface Option {
  label: string;
  hint: string;
  list: ChoiceList | null;
}

/** The "⋯" button on a row or location: always clean it, or never. */
export function ChoiceMenu({ choiceKey, label, itemKeys, safe, canAlwaysClean, disabled }: Props) {
  const { choices, choose } = useContext(ChoiceContext);
  const [open, setOpen] = useState(false);
  const [up, setUp] = useState(false);
  const wrap = useRef<HTMLDivElement>(null);
  const menu = useRef<HTMLDivElement>(null);

  const always = choiceKey in choices.always;
  const options: Option[] = [
    always
      ? { label: "Stop always cleaning", hint: "Back to being your call each time", list: null }
      : safe || !canAlwaysClean
        ? null
        : {
            label: "Always clean",
            hint: "Ticked on every scan and cleaned from the menu bar",
            list: "always" as const,
          },
    { label: "Never clean", hint: "Hidden from every scan. Undo in Settings", list: "never" as const },
  ].filter((option) => option !== null);

  useEffect(() => {
    if (!open) return;
    menu.current?.querySelector<HTMLElement>("[role=menuitem]")?.focus();
    const onDown = (event: MouseEvent) => {
      if (!wrap.current?.contains(event.target as Node)) setOpen(false);
    };
    window.addEventListener("mousedown", onDown);
    return () => window.removeEventListener("mousedown", onDown);
  }, [open]);

  const onKey = (event: KeyboardEvent) => {
    if (event.key === "Escape") {
      event.stopPropagation();
      setOpen(false);
      wrap.current?.querySelector<HTMLElement>(".icon-button")?.focus();
    }
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      const items = [...(menu.current?.querySelectorAll<HTMLElement>("[role=menuitem]") ?? [])];
      const at = items.indexOf(document.activeElement as HTMLElement);
      const next = (at + (event.key === "ArrowDown" ? 1 : -1) + items.length) % items.length;
      items[next]?.focus();
    }
  };

  return (
    <div
      className={`choice ${open ? "open" : ""}`}
      ref={wrap}
      onClick={(event) => event.stopPropagation()}
      onKeyDown={onKey}
    >
      <button
        className="icon-button small"
        aria-label={`Options for ${label}`}
        aria-haspopup="menu"
        aria-expanded={open}
        disabled={disabled}
        title="Always or never clean"
        onClick={(event) => {
          const rect = event.currentTarget.getBoundingClientRect();
          setUp(rect.bottom > window.innerHeight - 150);
          setOpen(!open);
        }}
      >
        <Icon name="more" size={14} />
      </button>
      {open && (
        <div className={`menu ${up ? "up" : ""}`} role="menu" ref={menu} aria-label={label}>
          {options.map((option) => (
            <button
              key={option.label}
              role="menuitem"
              onClick={() => {
                setOpen(false);
                if (!disabled) choose({ key: choiceKey, label, list: option.list, itemKeys });
              }}
            >
              {option.label}
              <small>{option.hint}</small>
            </button>
          ))}
        </div>
      )}
    </div>
  );
}
