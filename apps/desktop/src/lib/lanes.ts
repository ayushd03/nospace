// The three ways space comes back, in the order a user should work through them.

export type Lane = "safe" | "review" | "action";

interface LaneInfo {
  label: string;
  /** One line beside the label that says what the lane means. */
  note: string;
}

export const LANES: Record<Lane, LaneInfo> = {
  safe: { label: "Safe to clean", note: "Caches that rebuild themselves" },
  review: { label: "Review first", note: "Yours to decide, nothing is ticked for you" },
  action: { label: "Needs you", note: "Freed from the app that owns it, or by macOS" },
};
