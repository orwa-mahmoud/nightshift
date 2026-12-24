/** How large the room of a shift is, and where in it everything stands. */
import { allowanceSizes, type FloorActivity } from "../activity";
import type { Cast } from "../cast";
import { benchWidth } from "./bench";
import { stationWidth } from "./energy";
import type { Spot } from "./energy-route";
import { BETWEEN, DeskPlaces, WIDEST } from "./plan";
import { VIEW } from "./view";

export interface RoomSize {
  readonly width: number;
  readonly depth: number;
  readonly height: number;
}

/** Where the energy station stands, and how wide it is; no width when there is none. */
export type StationSpot = Spot & { readonly width: number };

/** How much wider than high the picture of the room usually is. */
const PICTURE = 1.8;
/** The room's plan: the bench, the shelf and the board along the back wall, an aisle, then the desks in rows. */
export const AISLE = 2.35;
export const FIRST_ROW = 4.15;
export const FRONT = 2;
export const EDGE = 0.6;
/** How far behind the front of its row the energy station stands. No desk stands before it: that side of the floor is its own. */
export const STATION_AT = 1.05;
/** The row it stands at, counted from the wall, where there are as many. */
const STATION_ROWS = 2;
export const SHELF = 2.5;
export const BENCH_AT = 0.95;
/** How far from the wall the furniture along it reaches. */
export const ALONG_WALL = BENCH_AT + 0.4;
/** The room between the desks and the energy station beside them. */
const STATION_GAP = 0.5;
/** How far the plan stays from the desks where candidates are judged, as the board behind their Judges is seen before the wall. */
const PLAN_GAP = 1.6;
/** A longer plan hangs on a larger board, in a higher room. */
const boardSize = (papers: number): { readonly width: number; readonly height: number } => {
  if (papers <= 6) return { width: 6.2, height: 2.75 };
  return papers <= 15 ? { width: 7.6, height: 3.1 } : { width: 10.5, height: 4.4 };
};
const OVER_BOARD = 1.3;

interface RoomFor {
  /** How many papers the plan has. */
  readonly papers: number;
  /** How many figures work the shift. */
  readonly figures: number;
  readonly places: Cast["seating"]["places"];
  readonly activity: FloorActivity;
}

interface Layout {
  readonly size: RoomSize;
  readonly board: { readonly width: number; readonly height: number };
  /** How wide the plan on the wall is. */
  readonly plan: number;
  /** How wide the bench is. */
  readonly seats: number;
  /** Where the desks go. */
  readonly places: DeskPlaces;
  readonly station: StationSpot;
}

/** The room a shift needs: as small as still holds its plan, its bench, its desks and its energy station. */
export const layoutOf = ({ papers, figures, places, activity }: RoomFor): Layout => {
  const board = boardSize(papers);
  const plan = board.width;
  const seats = benchWidth(figures);
  const stationAcross = stationWidth(allowanceSizes(activity));
  // The station has the right of the floor to itself, so no desk, figure or board comes between it and the person.
  // The plan hangs behind it, and where candidates are judged the desks keep clear of that too.
  const judged = activity.competitions.size > 0 ? EDGE + plan + PLAN_GAP - 1 : 0;
  const beside = Math.max(stationAcross === 0 ? 0 : stationAcross + STATION_GAP, judged);
  const along = EDGE + plan + SHELF + seats + EDGE + 0.9;
  const height = board.height + OVER_BOARD;
  const roomy = along - beside - 1;
  const layoutAt = (widest: number) => {
    const { width: across, rows } = new DeskPlaces(places, 0, 0, { widest, roomy });
    const [width, depth] = [Math.max(along, across + beside + 1), FIRST_ROW + (rows - 1) * BETWEEN.rows + FRONT];
    return { widest, width, depth, far: Math.max(width / PICTURE, depth * VIEW.y + height * Math.hypot(VIEW.x, VIEW.z)) };
  };
  // The rows that let the camera stand nearest, so everyone is as large as can be.
  const { widest, width, depth } = [(roomy + WIDEST) / 2, WIDEST].map(layoutAt).reduce((best, layout) => (layout.far < best.far ? layout : best), layoutAt(roomy));
  const desks = new DeskPlaces(places, -depth / 2 + FIRST_ROW, -depth / 2 + AISLE, { middle: -beside / 2, widest, roomy });
  // It stands no further out than the second row, so a long shift's empty rows do not come between it and the rest.
  const rows = Math.min(desks.rows, STATION_ROWS);
  const station = { x: width / 2 - EDGE - stationAcross, z: -depth / 2 + FIRST_ROW + (rows - 1) * BETWEEN.rows + FRONT - STATION_AT, width: stationAcross };
  return { size: { width, depth, height }, board, plan, seats, places: desks, station };
};
