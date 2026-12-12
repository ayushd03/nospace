// Mirrors the serialized types in `crates/core`. Keep the two in sync.

export type Safety = "safe" | "caution";
export type Mode = "delete" | "trash";
export type Category =
  | "browser"
  | "ide"
  | "package-manager"
  | "dev-tool"
  | "ai-model"
  | "app"
  | "messaging"
  | "media"
  | "backup"
  | "cloud"
  | "game"
  | "virtual-machine"
  | "project"
  | "system";

export interface Item {
  path: string;
  size: number;
  /** The target's safety, unless the user chose to always clean this item. */
  safety: Safety;
  /** When it was last worked on, Unix ms. For a build folder, its project. */
  modified: number | null;
  /** Worked on recently: shown, never ticked for the user. */
  recent: boolean;
}

export interface TargetReport {
  id: string;
  name: string;
  safety: Safety;
  impact: string;
  size: number;
  items: Item[];
}

export interface RuleReport {
  id: string;
  name: string;
  category: Category;
  size: number;
  targets: TargetReport[];
}

/** Space only the user can reclaim, such as a pending system update. */
export interface Advice {
  id: string;
  /** The rule it came from, for the icon. */
  ruleId: string;
  category: Category;
  title: string;
  detail: string;
  /** Zero when the size is unknown. */
  size: number;
  /** Button label and the System Settings link it opens, when there is one. */
  action: string | null;
  link: string | null;
}

export interface Report {
  size: number;
  rules: RuleReport[];
  advice: Advice[];
}

export interface Progress {
  done: number;
  total: number;
  rule: string;
  /** Bytes found so far. */
  found: number;
}

export interface CleanProgress {
  done: number;
  total: number;
  path: string;
  removed: boolean;
}

export interface DiskInfo {
  total: number;
  free: number;
}

export interface Selection {
  ruleId: string;
  targetId: string;
  paths: string[];
}

export interface Outcome {
  path: string;
  error: string | null;
  /** Moved to the Trash rather than deleted. */
  trashed: boolean;
}

/**
 * The user's standing decisions. Keys are an item's path or `rule/target`
 * for a whole row; values are labels shown in settings.
 */
export interface Choices {
  always: Record<string, string>;
  never: Record<string, string>;
  /** Folders whose contents every scan offers. Keys are paths. */
  folders: Record<string, string>;
}

export type ChoiceList = keyof Choices;

/** A rule that grew since the shell's baseline scan. */
export interface Growth {
  ruleId: string;
  name: string;
  bytes: number;
}

/** A report plus when it was taken and what grew, as the shell returns it. */
export interface Scanned {
  report: Report;
  /** Unix time in milliseconds. */
  at: number;
  growth: Growth[];
  growthSince: number | null;
}

export interface Settings {
  alert: boolean;
  thresholdGb: number;
  autoClean: boolean;
  keepRunning: boolean;
  launchAtLogin: boolean;
  mode: Mode;
}

/** One folder or file in the disk map. */
export interface Entry {
  path: string;
  size: number;
  isDir: boolean;
  /** Unix ms. */
  modified: number | null;
  /** Can be moved to the Trash from the map. */
  deletable: boolean;
  /** A folder inside home, which the user can track. */
  trackable: boolean;
}

export interface Breakdown {
  entries: Entry[];
  incomplete: boolean;
}
