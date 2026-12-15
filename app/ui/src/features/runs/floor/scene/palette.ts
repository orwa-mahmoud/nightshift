import type { StationState, WorkerRole } from "../replay";

/** The scene's colours, taken from the app's theme so the floor follows light and dark. */
export interface FloorPalette {
  readonly station: Readonly<Record<StationState, string>>;
  readonly worker: Readonly<Record<WorkerRole, string>>;
  readonly paused: string;
  readonly decision: string;
  /** The ring around a station whose work failed. */
  readonly failed: string;
  /** The line from a station to one it waits on. */
  readonly link: string;
  readonly label: string;
}

/** The materials of the workshop itself, the same in every theme: the hour lights them. */
export const MATERIALS = {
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
  mug: "#f08c6c",
  paper: "#fbfaf5",
} as const;
