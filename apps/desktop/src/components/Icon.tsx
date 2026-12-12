import { BRANDS } from "../lib/glyphs";
import type { Category } from "../lib/types";

const PATHS = {
  chevron: "M6 3.5 10.5 8 6 12.5",
  refresh: "M13 8a5 5 0 1 1-1.6-3.7M13 2.5v2.6h-2.6",
  sliders: "M2.5 5h5M11 5h2.5M2.5 11H5M8.5 11h5M9.2 3.2v3.6M6.8 9.2v3.6",
  reveal: "M2.5 4.5h3.6l1.2 1.5h6.2v6.5h-11zM7 9.2h3.4M9 7.8l1.4 1.4L9 10.6",
  external: "M6.5 3.5h-3v9h9v-3M9 3.5h3.5V7M12.2 3.8 7.5 8.5",
  check: "M3.5 8.5 6.5 11.5 12.5 4.5",
  close: "M4 4l8 8M12 4l-8 8",
  up: "M8 12.5v-9M4.5 7 8 3.5 11.5 7",
  more: "M3.4 8a.6.6 0 1 0 1.2 0a.6.6 0 1 0-1.2 0M7.4 8a.6.6 0 1 0 1.2 0a.6.6 0 1 0-1.2 0M11.4 8a.6.6 0 1 0 1.2 0a.6.6 0 1 0-1.2 0",
  lock: "M4.5 7.5h7v6h-7zM6 7.5V5.5a2 2 0 0 1 4 0v2",
  clock: "M8 2.5a5.5 5.5 0 1 0 0 11 5.5 5.5 0 0 0 0-11zM8 5v3l2 1.5",
  trash: "M3 4.5h10M6.5 4.5V3h3v1.5M4.5 4.5l.6 9h5.8l.6-9M7 7v4M9 7v4",
  pin: "M6 2.5h4l-.6 4.2 2.1 2.3h-7l2.1-2.3zM8 9v4.5",
  file: "M4 2.5h5l3 3v8H4zM9 2.5v3h3",
  // Category fallbacks, for rules without a tool mark.
  browser: "M8 2a6 6 0 1 0 0 12A6 6 0 0 0 8 2zM2 8h12M8 2c2.2 2 2.2 10 0 12M8 2c-2.2 2-2.2 10 0 12",
  ide: "M5.5 4.5 2 8l3.5 3.5M10.5 4.5 14 8l-3.5 3.5",
  "package-manager": "M2.5 5 8 2.2 13.5 5v6L8 13.8 2.5 11zM2.5 5 8 7.8 13.5 5M8 7.8v6",
  "dev-tool": "M2.5 3.5h11v9h-11zM5 6.5l2 1.5-2 1.5M8.5 9.5H11",
  "ai-model": "M8 2.5 2.5 5.5 8 8.5l5.5-3zM2.5 8 8 11l5.5-3M2.5 10.5 8 13.5l5.5-3",
  app: "M2.5 3.5h11v9h-11zM2.5 6h11",
  messaging: "M2.5 3.5h11v7.5H7.5L4.5 13.5V11h-2z",
  media: "M2.5 3.5h11v9h-11zM6.8 6.2v3.6L9.8 8z",
  backup: "M5 2h6v12H5zM7.3 12h1.4",
  cloud: "M4.8 12.5a2.8 2.8 0 0 1-.4-5.6 3.8 3.8 0 0 1 7.3-.6 2.8 2.8 0 0 1 .5 6.2z",
  game: "M5.2 5h5.6a3 3 0 0 1 3 3.2l-.2 1.5a1.8 1.8 0 0 1-3.2.8L9.6 9.5H6.4l-.8 1a1.8 1.8 0 0 1-3.2-.8l-.2-1.5A3 3 0 0 1 5.2 5zM5 6.8v2M4 7.8h2",
  "virtual-machine": "M2 3.5h12v8H2zM5.5 14h5M8 11.5V14M5 6h3v3H5z",
  project: "M2 4.5h4l1.3 1.5H14v6.5H2z",
  system: "M2.5 9.5h11v3h-11zM4 9.5l1.2-5h5.6l1.2 5M11 11h.01",
} as const;

export type IconName = keyof typeof PATHS;

/** Hand-drawn 16px line icons. */
export function Icon({ name, size = 16 }: { name: IconName; size?: number }) {
  return (
    <svg
      className="icon"
      width={size}
      height={size}
      viewBox="0 0 16 16"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.4"
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
    >
      <path d={PATHS[name]} />
    </svg>
  );
}

/** Rules and advice with no tool mark but a fitting line icon. */
const OWN: Partial<Record<string, IconName>> = {
  trash: "trash",
  "full-disk-access": "lock",
  "time-machine-snapshots": "clock",
};

/** The tool's own mark when there is one, else its category's icon. */
export function Glyph({ id, category }: { id: string; category: Category }) {
  const brand = BRANDS[id];
  if (!brand) return <Icon name={OWN[id] ?? category} />;
  return (
    <svg className="icon" width="16" height="16" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
      <path d={brand} />
    </svg>
  );
}
