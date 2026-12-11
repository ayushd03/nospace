const UNITS = ["B", "KB", "MB", "GB", "TB"];

/** Value and unit separately, for layouts that style them differently. */
export function splitSize(bytes: number): [string, string] {
  let value = Math.max(0, bytes);
  let unit = 0;
  while (value >= 1000 && unit < UNITS.length - 1) {
    value /= 1000;
    unit += 1;
  }
  const digits = unit === 0 || value >= 100 ? 0 : 1;
  return [value.toFixed(digits), UNITS[unit]];
}

/** Decimal units, matching Finder and most disk tools. */
export const formatSize = (bytes: number) => splitSize(bytes).join(" ");

const HOME = /^(\/Users\/[^/]+|\/home\/[^/]+|[A-Z]:\\Users\\[^\\]+)/;

/** Folder names that say nothing on their own, such as an app's `Cache`. */
const GENERIC = new Set([
  "Cache",
  "Caches",
  "Code Cache",
  "GPUCache",
  "DawnCache",
  "DawnGraphiteCache",
  "DawnWebGPUCache",
  "CacheStorage",
  "Render Files",
  "Transcoded Media",
  "Media",
  "media",
]);

/**
 * A path as [folder, name], with the home folder shortened to `~`. A generic
 * name gets the app it belongs to, so "Code Cache" reads "Notion › Code Cache".
 */
export function splitPath(path: string): [string, string] {
  const short = path.replace(HOME, "~");
  const cut = Math.max(short.lastIndexOf("/"), short.lastIndexOf("\\"));
  const folder = short.slice(0, cut + 1);
  const name = short.slice(cut + 1);
  if (!GENERIC.has(name)) return [folder, name];
  const parts = folder.split(/[\\/]/).filter(Boolean);
  const after = (segment: string) => {
    const at = parts.indexOf(segment);
    return at >= 0 ? parts[at + 1] : undefined;
  };
  const owner = after("Containers") ?? after("Application Support") ?? parts.at(-1);
  const container = parts.includes("Containers") && name === "Caches";
  return [folder, container ? (owner ?? name) : `${owner} › ${name}`];
}

export const plural = (count: number, noun: string) =>
  `${count.toLocaleString()} ${noun}${count === 1 ? "" : "s"}`;

/** How long ago `then` was, in words short enough for a status line. */
export function ago(then: number, now: number): string {
  const minutes = Math.floor((now - then) / 60_000);
  if (minutes < 1) return "just now";
  if (minutes < 60) return `${minutes} min ago`;
  const hours = Math.floor(minutes / 60);
  return hours < 24 ? `${hours} h ago` : `${Math.floor(hours / 24)} d ago`;
}
