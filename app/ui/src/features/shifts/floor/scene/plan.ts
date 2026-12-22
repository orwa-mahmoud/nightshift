import type { Vector3Like } from "three";
import type { CharacterTag } from "../cast";
import type { WorkerRole } from "../replay";
import { type Chair, type DeskSeat, type DeskSize, SIDES, type StandingDesk } from "../seating";
import type { Stage } from "../stage";
import { SEAT_HEIGHT } from "./bench";
import type { Box, Spot } from "./energy-route";

/** A desk's own measures. Everything on it is placed from the middle of its first workplace, so it grows to one side and nobody moves. */
export const DESK = { width: 2.15, depth: 1, height: 0.82, top: 0.865 } as const;
/** How far one workplace is from the next. */
export const WORKPLACE = 1.8;
/** Where a workplace's screen stands, turned to its chair. */
export const SCREEN = { x: -0.5, z: -0.16, turn: 0.5 } as const;
/** The first chair of each side, from the first workplace; the next ones stand a workplace apart. A far chair looks out between two screens. */
const CHAIRS = { near: { x: 0.66, z: 0.86 }, far: { x: 0.4, z: -0.86 } } as const;
/** Whoever makes the work looks into its screen; whoever reads it looks across the desk. */
const FACINGS = { near: Math.atan2(SCREEN.x - CHAIRS.near.x, SCREEN.z - CHAIRS.near.z), far: 0 } as const;
/** Where a paper lies at a workplace: the item's own at the first. */
export const PAPER = { x: 0.8, y: DESK.top + 0.01, z: 0.28 } as const;
/** Where a paper lies that is read across the desk, from the middle of the workplace its reader sits at: within reach of its chair. */
const READ_AT = { x: CHAIRS.far.x + 0.12, z: -0.28 } as const;
/** How high somebody sits. */
export const SITS = SEAT_HEIGHT - 0.21;

/** The room between the desks: a way beside each column, and one behind each row of chairs, where the names of the next row stand clear of this one. */
export const BETWEEN = { columns: 1.65, rows: 3.4 } as const;
/** How far apart columns stand at most where the room is wide. */
const ROOMY = 2.9;
const MOST_COLUMNS = 4;
/** As wide as a row of desks may get before the rest stand behind it. */
const WIDEST = MOST_COLUMNS * (DESK.width + BETWEEN.columns);
/** How far the way along a column is from its right edge, and the one along a row from the desks' middle. */
const WAY = { column: 0.2, row: 1.7 } as const;

/** A chair on the floor and which way it faces. */
export interface ChairSpot extends Spot {
  readonly facing: number;
}

export const workplacesOf = ({ near, far }: DeskSize): number => Math.max(near, far, 1);
export const widthOf = (size: DeskSize): number => DESK.width + (workplacesOf(size) - 1) * WORKPLACE;

/** A chair, from the middle of its desk's first workplace. */
export const chairOf = ({ side, index }: Chair): ChairSpot => ({ x: CHAIRS[side].x + index * WORKPLACE, z: CHAIRS[side].z, facing: FACINGS[side] });

/** What two measures of the same thing may differ by. */
const HARDLY = 1e-6;
const isLevel = (left: number, right: number): boolean => Math.abs(left - right) < HARDLY;

/** The places desks stand in: in rows before the wall, each column as wide as its largest desk. */
export class DeskPlaces {
  readonly width: number;
  readonly rows: number;
  readonly #columns: readonly { readonly left: number; readonly right: number; readonly desk: number }[];
  readonly #sizes: readonly DeskSize[];

  /** `first` is the z of the first row, `aisle` that of the way before it, `middle` the x the columns stand around. Where `room` is less than a full row takes, there are more rows instead, though two desks always stand beside each other. */
  constructor(sizes: readonly DeskSize[], private readonly first: number, readonly aisle: number, middle = 0, private readonly room = WIDEST) {
    this.#sizes = sizes.length === 0 ? [{ near: 1, far: 0 }] : sizes;
    const widths = this.#fit();
    const desks = widths.reduce((sum, width) => sum + width, 0);
    const between = Math.min(ROOMY, Math.max(BETWEEN.columns, (room - desks) / widths.length));
    this.width = desks + between * widths.length;
    this.rows = Math.ceil(this.#sizes.length / widths.length);
    let left = middle - this.width / 2;
    this.#columns = widths.map((desk) => {
      const column = { left, right: left + desk + between, desk };
      left = column.right;
      return column;
    });
  }

  /** The widths of as many columns as fit beside each other. */
  #fit(): readonly number[] {
    for (let count = Math.min(MOST_COLUMNS, this.#sizes.length); count > 1; count -= 1) {
      const widths = this.#widths(count);
      if (widths.reduce((sum, width) => sum + width + BETWEEN.columns, 0) <= (count > 2 ? Math.min(WIDEST, this.room) : WIDEST) + HARDLY) return widths;
    }
    return this.#widths(1);
  }

  #widths(columns: number): readonly number[] {
    return Array.from({ length: columns }, (_, column) => Math.max(...this.#sizes.filter((_size, place) => place % columns === column).map(widthOf)));
  }

  /** The middle of the first workplace of the desk at a place. */
  at(place: number): Spot {
    const column = this.#columns[place % this.#columns.length];
    const size = this.#sizes[place];
    const middle = column === undefined ? 0 : (column.left + column.right) / 2;
    return { x: middle - (size === undefined ? 0 : widthOf(size) - DESK.width) / 2, z: this.first + Math.floor(place / this.#columns.length) * BETWEEN.rows };
  }

  /** The place whose desk stands right before that of `place`, nearer to the person; there may be no desk there. */
  before(place: number): number {
    return place + this.#columns.length;
  }

  chair(place: number, chair: Chair): ChairSpot {
    const [desk, from] = [this.at(place), chairOf(chair)];
    return { x: desk.x + from.x, z: desk.z + from.z, facing: from.facing };
  }

  /** Behind a chair, on the way along its row. */
  behind(place: number, chair: Chair): Spot {
    const desk = this.at(place);
    return { x: desk.x + chairOf(chair).x, z: this.#rowWay(desk.z + chairOf(chair).z) };
  }

  /** The way between two places of the room, round the desks and not through them; its last point is `to`. */
  way(from: Spot, to: Spot): readonly Spot[] {
    const [out, back] = [this.#toAisle(from), this.#toAisle(to)];
    const [turnsOut, turnsIn] = [out[1], back[1]];
    // Along one column there is no need for the aisle, and along one row none for the column either.
    if (turnsOut !== undefined && turnsIn !== undefined && isLevel(turnsOut.x, turnsIn.x)) {
      const points = isLevel(turnsOut.z, turnsIn.z) ? 1 : 2;
      out.length = points;
      back.length = points;
    }
    return [...out, ...back.reverse(), { x: to.x, z: to.z }];
  }

  /** The z of the way behind the chairs that a place among the desks is reached from. */
  #rowWay(z: number): number {
    const row = this.first + Math.round((z - this.first) / BETWEEN.rows) * BETWEEN.rows;
    return Math.max(this.aisle, row + (z < row ? -WAY.row : WAY.row));
  }

  #toAisle({ x, z }: Spot): Spot[] {
    const row = this.#rowWay(z);
    if (z <= this.first - WAY.row || row <= this.first - WAY.row) return [{ x, z: this.aisle }];
    const column = this.#columns.find((each) => x < each.right) ?? this.#columns.at(-1);
    const way = (column?.right ?? x) - WAY.column;
    return [{ x, z: row }, { x: way, z: row }, { x: way, z: this.aisle }];
  }
}

/** One occupied chair and whoever sits there. */
export interface SeatPlan extends DeskSeat {
  /** The same for as long as the chair stands. */
  readonly id: string;
  /** The agent in the shift, such as `reviewer-ab12`: the key `FloorScene.figureOf` takes. */
  readonly agentId: string;
  readonly figureId: string;
  readonly role: WorkerRole;
  /** The number of the candidate it builds, or its own as a judge. */
  readonly number: number | null;
  readonly character: CharacterTag | null;
  /** Whether it is at work just now, rather than waiting or asleep. */
  readonly working: boolean;
  /** Where it sits in the room, its feet on the floor. */
  readonly at: Vector3Like;
  /** Which way the chair faces, as a turn about the vertical; 0 looks at the person. */
  readonly facing: number;
}

/** One desk and everyone at it. */
export interface DeskPlan {
  readonly id: string;
  /** Null for the coordinator's own desk. */
  readonly itemId: string | null;
  /** The middle of its top. */
  readonly middle: Vector3Like;
  readonly width: number;
  /** Where the item's paper lies on it, and how far that is turned about the vertical. */
  readonly paper: { readonly at: Vector3Like; readonly turn: number };
  /** Where a paper lies that the agent of each chair makes or reads, within its reach: for those who are away too. */
  readonly papers: ReadonlyMap<string, Vector3Like>;
  readonly seats: readonly SeatPlan[];
}

/** The floor at one moment, in the room's own measures: what a part of the scene needs to take its place at a desk. */
export interface FloorPlan {
  readonly desks: readonly DeskPlan[];
  /** The floor there is. */
  readonly bounds: Box;
  /** What stands on it. */
  readonly obstacles: readonly Box[];
}

const topOf = (places: DeskPlaces, desk: StandingDesk): Box => {
  const { x, z } = places.at(desk.place);
  return { minX: x - DESK.width / 2, maxX: x - DESK.width / 2 + widthOf(desk), minZ: z - DESK.depth / 2, maxZ: z + DESK.depth / 2 };
};

const seatsOf = (stage: Stage, places: DeskPlaces, desk: StandingDesk): readonly SeatPlan[] =>
  stage.actors.flatMap(({ seat, workerId, figureId, role, number, character, asleep, waits }): readonly SeatPlan[] => {
    if (seat?.deskId !== desk.id || workerId === null || role === null) return [];
    const { x, z, facing } = places.chair(desk.place, seat);
    return [{ ...seat, id: `${desk.id}/${seat.side}${String(seat.index)}`, agentId: workerId, figureId, role, number, character, working: !asleep && !waits, at: { x, y: SITS, z }, facing }];
  }).sort((left, right) => Number(left.side === SIDES.far) - Number(right.side === SIDES.far) || left.index - right.index);

/** The plan of a moment, for a room with `furniture` of its own besides the desks. */
export const planOf = (stage: Stage, places: DeskPlaces, bounds: Box, furniture: readonly Box[]): FloorPlan => ({
  desks: stage.desks.map((desk) => {
    const top = topOf(places, desk);
    const { x, z } = places.at(desk.place);
    return {
      id: desk.id,
      itemId: desk.itemId,
      middle: { x: (top.minX + top.maxX) / 2, y: DESK.top, z },
      width: widthOf(desk),
      paper: { at: { x: x + PAPER.x, y: PAPER.y, z: z + PAPER.z }, turn: 0 },
      papers: new Map([...desk.chairs].map(([agentId, { side, index }]) => {
        const lies = side === SIDES.near ? PAPER : READ_AT;
        return [agentId, { x: x + index * WORKPLACE + lies.x, y: PAPER.y, z: z + lies.z }];
      })),
      seats: seatsOf(stage, places, desk),
    };
  }),
  bounds,
  obstacles: [...furniture, ...stage.desks.map((desk) => topOf(places, desk))],
});
