import type { CheckState } from "../lib/selection";

interface Props {
  state: CheckState;
  label: string;
  disabled?: boolean;
  onToggle: () => void;
}

/** A three-state checkbox drawn to match the rest of the app. */
export function Check({ state, label, disabled, onToggle }: Props) {
  return (
    <button
      type="button"
      role="checkbox"
      className={`check ${state}`}
      aria-checked={state === "some" ? "mixed" : state === "all"}
      aria-label={label}
      disabled={disabled}
      onClick={(event) => {
        event.stopPropagation();
        onToggle();
      }}
    >
      <svg viewBox="0 0 12 12" aria-hidden="true">
        <path d={state === "some" ? "M3 6h6" : "M2.6 6.4 5 8.6 9.4 3.6"} />
      </svg>
    </button>
  );
}
