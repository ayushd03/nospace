// The three ways space comes back, in the order a user should work through them.

export type Lane = "safe" | "review" | "action";

interface LaneInfo {
  label: string;
  /** One line beside the label that says what the lane means. */
  note: string;
}

export const LANES: Record<Lane, LaneInfo> = {
  safe: { label: "Safe to clean", note: "Rebuildable caches and your Always clean choices" },
  review: { label: "Review first", note: "Yours to decide, nothing is ticked for you" },
  action: { label: "Needs you", note: "Managed by the app or macOS. Space recovered varies." },
};
