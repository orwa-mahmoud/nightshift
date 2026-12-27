import type { LeaveReason } from "@contracts/timeline";
import type { StationState, WorkerRole } from "../replay";

/** The scene's colours, taken from the app's theme so the floor follows light and dark. */
export interface FloorPalette {
  readonly station: Readonly<Record<StationState, string>>;
  /** The floor while the shift waits. */
  readonly labels?: { readonly plan: string; readonly parking: string; readonly item: (number: number) => string; readonly role: (role: WorkerRole, number: number | null) => string; readonly left: Readonly<Record<LeaveReason, string>> };
  readonly paused: string;
  readonly decision: string;
  /** The mark on an item whose work failed. */
  readonly failed: string;
}

/** The materials of the workshop itself, the same in every theme: the hour lights them. */
export const MATERIALS = {
  /** Something went wrong with somebody, and those who come to its help. */
  alarm: "#d6383d",
  cap: "#f2b04c",
  cork: "#d9a877",
  ink: "#27304a",
  boards: "#e6bd8f",
  wood: "#c98f5a",
  woodDark: "#8a5a34",
  metal: "#5b6478",
  screen: "#141a2e",
  shell: "#f4f6fb",
  visor: "#1b2238",
  bulb: "#ffd48a",
  leaf: "#4fa36c",
  leafLight: "#7cc48f",
  pot: "#d97757",
  sofa: "#6f7fd8",
  cushion: "#f2b5a7",
  linen: "#fff8ea",
  linenFold: "#d8c7a6",
  mug: "#f08c6c",
  paper: "#fbfaf5",
} as const;

/** The pieces that fly when an item is done. */
export const CONFETTI = [MATERIALS.sofa, MATERIALS.cap, MATERIALS.leaf, "#e57373", "#9b7fd4"] as const;
