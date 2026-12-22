import { DirectionalLight, HemisphereLight, type Object3D, PCFShadowMap, PerspectiveCamera, Raycaster, Scene, Timer, Vector2, Vector3, WebGLRenderer } from "three";
import { OrbitControls } from "three/examples/jsm/controls/OrbitControls.js";
import { allowanceSizes, type FloorActivity, NO_ACTIVITY } from "./activity";
import type { Cast, Figure } from "./cast";
import { sideBySide } from "./choreography";
import { STATION_STATES, type WorkerRole } from "./replay";
import { Bench, benchWidth } from "./scene/bench";
import { Board } from "./scene/board";
import { Burst, CHEERS } from "./scene/burst";
import { BOARD } from "./scene/competition";
import { Director } from "./scene/director";
import { Desk } from "./scene/desk";
import { stationWidth } from "./scene/energy";
import type { Box, Spot as FloorSpot } from "./scene/energy-route";
import { Errands, type Spot } from "./scene/errands";
import type { DirectedFigure } from "./scene/figure";
import { type FloorPalette, MATERIALS } from "./scene/palette";
import { type ChairSpot, BETWEEN, DeskPlaces, type FloorPlan, planOf, SITS, WIDEST, workplacesOf } from "./scene/plan";
import { arrange } from "./scene/plates";
import { type Pose, POSES } from "./scene/poses";
import { Robot } from "./scene/robot";
import { Room, WALL_AT } from "./scene/room";
import { at, discard } from "./scene/shapes";
import { skyAt, skyBackground } from "./scene/sky";
import { type SceneWords, Shows } from "./scene/shows";
import { clockAt, RUN_ON_MS, type SceneClock, type Timing } from "./scene/timing";
import { LEAVE_REASONS, type LeaveReason } from "@contracts/timeline";
import { Crew } from "./scene/crew";
import { type DeskSeat, LEAD_DESK, SIDES, type StandingDesk } from "./seating";
import type { Actor, Departure, Paper, Stage } from "./stage";
import { SECOND_MS } from "@core/time";

export type { FloorPalette } from "./scene/palette";

/** What a click on the floor landed on. */
export type FloorPick = { readonly kind: "station"; readonly itemId: string } | { readonly kind: "worker"; readonly workerId: string } | { readonly kind: "decision"; readonly decisionId: string };

const FIELD_OF_VIEW = 32;
/** Where the camera looks from, as a direction from the middle of the room. */
const VIEW = new Vector3(0.1, 0.62, 1).normalize();
/** How much wider than high the picture of the room usually is. */
const PICTURE = 1.8;
/** How much of the picture the room may fill. */
const SPARE_ROOM = 0.97;
const SHADOW_SIZE = 2048;
const SHADOW_BLUR = 3;
/** The longest step one frame takes, so a window that slept does not jump. */
const LONGEST_FRAME = 0.1;
/** A press that moves less than this many pixels is a click; more is a drag of the camera. */
const CLICK_SLOP_PX = 5;

/** The room's plan: the bench, the shelf and the board along the back wall, an aisle, then the desks in rows. */
const AISLE = 2.35;
const FIRST_ROW = 4.15;
const FRONT = 2;
const EDGE = 0.6;
/** How far behind the front of its row the energy station stands. No desk stands before it: that side of the floor is its own. */
const STATION_AT = 1.05;
/** The row it stands at, counted from the wall, where there are as many. */
const STATION_ROWS = 2;
const SHELF = 2.5;
const BENCH_AT = 0.95;
/** How far from the wall the furniture along it reaches. */
const ALONG_WALL = BENCH_AT + 0.4;
/** The room between the desks and the energy station beside them. */
const STATION_GAP = 0.5;
/** How far the plan stays from the desks where candidates are judged, as the board behind their Judges is seen before the wall. */
const PLAN_GAP = 1.6;
/** How far before the wall somebody stands to reach a paper. */
const AT_BOARD = 0.85;
/** A longer plan hangs on a larger board, in a higher room. */
const boardSize = (papers: number): { readonly width: number; readonly height: number } => {
  if (papers <= 6) return { width: 6.2, height: 2.75 };
  return papers <= 15 ? { width: 7.6, height: 3.1 } : { width: 10.5, height: 4.4 };
};
const OVER_BOARD = 1.3;
const FACING_PERSON = 0;
const FACING_WALL = Math.PI;
/** Closer than this, a figure is already where it is going. */
const THERE = 0.05;
/** Closer than this, a desk stands in its place. */
const STANDS = 0.01;

/** How long each beat lasts, in seconds of an ordinary walk: long enough to be seen and read. */
const BEATS = {
  /** Taking a paper from a desk. */
  hand: 0.45,
  /** The coordinator stamps an item it closes, at its desk, before it hangs it up. */
  stamp: 0.8,
  /** Pinning a decision's note on the decisions board. */
  write: 1.1,
} as const;

/** How somebody looks when it leaves its item, by why: how its last moments at the desk go, and how long they take. */
const LEAVING: Readonly<Record<Exclude<LeaveReason, typeof LEAVE_REASONS.takenOff>, readonly { readonly pose: Pose; readonly seconds: number }[]>> = {
  // Out of energy: it slows down, then goes limp.
  [LEAVE_REASONS.outOfUsage]: [{ pose: POSES.weary, seconds: 1.6 }],
  // Locked out: it throws up its hands before it gives in.
  [LEAVE_REASONS.signedOut]: [{ pose: POSES.lost, seconds: 1.3 }],
  // Sudden.
  [LEAVE_REASONS.crashed]: [],
  [LEAVE_REASONS.stuck]: [{ pose: POSES.lost, seconds: 0.8 }, { pose: POSES.weary, seconds: 0.9 }],
};
/** One crew sets off this long after the one before it, so several are each seen. */
const NEXT_CREW = 1.1;
/** How long somebody carried off rests before it comes back to the bench. */
const REST = 1.2;

const mark = (pick: FloorPick | null, ...nodes: readonly Object3D[]): void => {
  for (const node of nodes) node.userData = pick === null ? {} : { pick };
};

/** What a part stands for: its own mark, or that of the nearest thing it belongs to. */
const pickOf = (node: Object3D | null): FloorPick | undefined => {
  if (node === null) return undefined;
  return (node.userData as { pick?: FloorPick }).pick ?? pickOf(node.parent);
};

/** Whether a part is shown: hidden with anything it belongs to. */
const isShown = (node: Object3D | null): boolean => node === null || (node.visible && isShown(node.parent));

const decisionPick = (papers: readonly Paper[]): FloorPick | null => {
  const decisionId = papers.flatMap((paper) => paper.decisionIds).at(-1);
  return decisionId === undefined ? null : { kind: "decision", decisionId };
};

const isClosed = (paper: Paper): boolean => paper.state === STATION_STATES.done || paper.state === STATION_STATES.stopped;

/** One figure and what it has to do. */
interface Player {
  readonly figure: Figure;
  readonly robot: Robot;
  readonly errands: Errands;
  /** Its place on the bench. */
  readonly place: number;
  /** Where its errands leave it, so the next one starts there. */
  where: Vector3;
  /** The chair it sits on now; null while it is on its way or on the bench. */
  sits: DeskSeat | null;
  /** When it was seen to sit down there, in the shift's time; null when a jump put it there. */
  satAt: number | null;
}

/** Where everyone and every desk was when the room was built again, in the measures of the new one. */
interface Stood {
  readonly desks: ReadonlyMap<string, { readonly at: Vector3; readonly facing: number }>;
  readonly figures: ReadonlyMap<string, { readonly at: Vector3; readonly facing: number; readonly seated: boolean; readonly sits: DeskSeat | null }>;
}

/** What a figure has to fetch and bring when the floor changes. */
interface Trip {
  /** Papers to hang back on the board, ticked when they are done. */
  readonly hang: string[];
  /** Papers to take from the board to the item's desk. */
  readonly take: string[];
  /** Of the papers it hangs, those it closes as the coordinator: it stamps them first. */
  readonly stamp: string[];
}

const NO_TRIP: Trip = { hang: [], take: [], stamp: [] };

/** Decisions one figure brings to the decisions board, and where it stands to pin them. */
interface Notes {
  readonly decisionIds: readonly string[];
  readonly at: Vector3;
}

/** Everything one figure has to act out for a change. */
interface Cue {
  readonly trip: Trip;
  readonly notes: Notes | undefined;
  /** It left its item before it was done. */
  readonly departure: Departure | undefined;
  /** The desk it rolls in: the one it is first to sit down at. */
  readonly rolls: StandingDesk | undefined;
}

/** Writes down what each figure has to do, under the figure. */
class Trips {
  readonly all = new Map<string, Trip>();
  readonly #coordinator: string | undefined;

  constructor(private readonly now: Stage) {
    this.#coordinator = now.actors.find((actor) => actor.coordinates)?.figureId;
  }

  #of(figureId: string): Trip {
    const trip = this.all.get(figureId) ?? { hang: [], take: [], stamp: [] };
    this.all.set(figureId, trip);
    return trip;
  }

  /** What becomes of one item's paper between the two moments. While its desk stands it lies there, whoever works it. */
  follow(was: Paper, paper: Paper): void {
    if (paper.left !== null) return;
    const [first] = paper.holders;
    if (first === undefined) this.#handBack(was, paper);
    else if (was.holders.length === 0 && was.left === null && this.now.desks.some((desk) => desk.itemId === paper.itemId)) this.#of(first).take.push(paper.itemId);
  }

  /** Nobody has it any more: the last who did hangs it up, and the coordinator stamps the ones it closes itself. */
  #handBack(was: Paper, paper: Paper): void {
    const closes = isClosed(paper) && !isClosed(was);
    const by = was.holders.at(-1) ?? (closes ? this.#coordinator : undefined);
    if (by === undefined) return;
    this.#of(by).hang.push(paper.itemId);
    if (closes && by === this.#coordinator) this.#of(by).stamp.push(paper.itemId);
  }
}

/** Every change of hands between two moments, as what each figure has to do about it. */
const tripsBetween = (before: Stage, now: Stage): ReadonlyMap<string, Trip> => {
  const trips = new Trips(now);
  const previous = new Map(before.papers.map((paper) => [paper.itemId, paper]));
  for (const paper of now.papers) {
    const was = previous.get(paper.itemId);
    if (was !== undefined) trips.follow(was, paper);
  }
  return trips.all;
};

const sameChair = (one: DeskSeat | null, other: DeskSeat | null): boolean => one?.deskId === other?.deskId && one?.side === other?.side && one?.index === other?.index;

/** A moment as it was before any desk but the `known` ones came into the room: whoever sits at another has yet to bring it. */
const beforeDesks = (stage: Stage, known: ReadonlyMap<string, unknown>): Stage => ({
  ...stage,
  desks: stage.desks.filter(({ id }) => known.has(id)),
  actors: stage.actors.map((actor) => (actor.seat === null || known.has(actor.seat.deskId) ? actor : { ...actor, seat: null, asleep: true })),
});

/** The desks that go from one item to another with this change, by the new one: nobody sat there any more, and they stay where they stand. */
const handedOn = (before: Stage, now: Stage): ReadonlyMap<string, string> => new Map(now.desks.flatMap((desk) => {
  const was = before.desks.find((known) => known.place === desk.place);
  return was === undefined || was.id === desk.id || before.actors.some((actor) => actor.seat?.deskId === was.id) ? [] : [[desk.id, was.id] as const];
}));

/** The desks that came with this change and are rolled in, by the figure that does: the first to sit there, if it comes from the bench. */
const rolledIn = (before: Stage, now: Stage, handed: ReadonlyMap<string, string>): ReadonlyMap<string, StandingDesk> => {
  const rolls = new Map<string, StandingDesk>();
  for (const desk of now.desks) {
    if (workplacesOf(desk) > 1 || handed.has(desk.id) || before.desks.some((known) => known.id === desk.id)) continue;
    const first = now.actors.find((actor) => actor.seat?.deskId === desk.id);
    if (first !== undefined && before.actors.find((actor) => actor.figureId === first.figureId)?.seat === null) rolls.set(first.figureId, desk);
  }
  return rolls;
};

/**
 * The shift floor in 3D, as a workshop. The plan hangs on the wall, a paper for each item. Everyone
 * who works the shift waits on the bench, asleep, in the colour of its model; everyone on one
 * item shares its desk, which the first of them brings with the item's paper, and it goes once the paper is back on the wall. It draws the `Stage` it is
 * given and reports clicks; it decides nothing.
 */
export class FloorScene {
  /** How fast everyone moves; 1 is their ordinary walk. */
  pace = 1;
  #timing: Timing = { kind: "live" };
  /** The person's own clock when the shift's time was put where it is. */
  #timedAt = 0;
  /** How many milliseconds a time that stands has run on since its moment was acted out. */
  #ranOn = RUN_ON_MS;
  readonly #renderer: WebGLRenderer;
  readonly #scene = new Scene();
  readonly #camera = new PerspectiveCamera(FIELD_OF_VIEW, 1, 0.1, 300);
  readonly #director: Director;
  #following = false;
  onManualCamera?: () => void;

  direct(on: boolean): void {
    if (this.#following && !on) this.#director.reset();
    this.#following = on && !this.reducedMotion;
  }

  readonly #controls: OrbitControls;
  /** The light of the sky from above, and what the floor gives back of it. */
  readonly #ambient = new HemisphereLight(0xffffff, MATERIALS.boards, 1);
  readonly #sun = new DirectionalLight(0xffffff, 1);
  readonly #players = new Map<string, Player>();
  readonly #desks = new Map<string, Desk>();
  /** The place each desk stands in. */
  readonly #placed = new Map<string, number>();
  #places = new DeskPlaces([], 0, 0);
  /** Until the first moment of a room built again is shown. */
  #stood: Stood | null = null;
  /** The desks on their way from where they stood in the last room, and the place each rolls to. */
  readonly #rolling = new Map<Desk, FloorSpot>();
  readonly #raycaster = new Raycaster();
  readonly #resize: ResizeObserver;
  readonly #timer = new Timer();
  #bursts: Burst[] = [];
  #built: Object3D[] = [];
  #room: Room | null = null;
  #board: Board | null = null;
  #size = { width: 12, depth: 8, height: 4 };
  #benchX = 0;
  #bench: Bench | null = null;
  #stage: Stage | null = null;
  #papers = new Map<string, Paper>();
  /** Items whose paper somebody is still bringing to their desk. */
  readonly #coming = new Set<string>();
  /** The stretchers on the floor, each with the desk it goes to. */
  #crews: { readonly crew: Crew; readonly deskId: string }[] = [];
  /** Decisions whose note somebody is on the way to pin up: the board shows them once it is there. */
  readonly #unwritten = new Set<string>();
  #lamps = 1;
  /** Whether something on show still waits for an errand to bring it up to date. */
  #behind = false;
  /** Whether the person has turned the view: it stays where they left it. */
  #moved = false;
  /** Whether a room has been on show, so the view goes on from there. */
  #opened = false;
  #frame = 0;
  #shows: Shows;
  #activity: FloorActivity = NO_ACTIVITY;
  #words: SceneWords | null = null;
  #plan: FloorPlan | null = null;
  /** Counts up each time somebody sits down or gets up, or a desk comes to its place. */
  #seated = 0;
  #station: FloorSpot & { readonly width: number } = { x: 0, z: 0, width: 0 };
  #pressedAt: Vector2 | null = null;

  constructor(
    private readonly container: HTMLElement,
    private palette: FloorPalette,
    private readonly reducedMotion: boolean,
    private readonly onPick: (pick: FloorPick) => void,
  ) {
    this.#renderer = new WebGLRenderer({ antialias: true, alpha: true });
    this.#renderer.setPixelRatio(Math.min(window.devicePixelRatio, 2));
    this.#renderer.shadowMap.enabled = true;
    this.#renderer.shadowMap.type = PCFShadowMap;
    container.appendChild(this.#renderer.domElement);
    this.#sun.castShadow = true;
    this.#sun.shadow.mapSize.set(SHADOW_SIZE, SHADOW_SIZE);
    this.#sun.shadow.bias = -0.0004;
    this.#sun.shadow.normalBias = 0.03;
    this.#sun.shadow.radius = SHADOW_BLUR;
    this.#shows = this.#newShows();
    this.#scene.add(this.#ambient, this.#sun, this.#sun.target, this.#shows.group);
    this.#controls = new OrbitControls(this.#camera, this.#renderer.domElement);
    this.#director = new Director(this.#controls);
    this.#controls.enableDamping = !reducedMotion;
    this.#controls.maxPolarAngle = Math.PI / 2.1;
    this.#controls.minDistance = 5;
    this.#renderer.domElement.addEventListener("pointermove", this.#drag);
    this.#renderer.domElement.addEventListener("pointercancel", this.#cancel);
    this.#renderer.domElement.addEventListener("wheel", this.#manual, { passive: true });
    this.#resize = new ResizeObserver(() => { this.#fit(); });
    this.#resize.observe(container);
    this.#renderer.domElement.addEventListener("pointerdown", this.#press);
    this.#renderer.domElement.addEventListener("pointerup", this.#release);
    document.addEventListener("visibilitychange", this.#look);
    this.setTime(Date.now());
    this.#fit();
    this.#loop();
  }

  /** Whether somebody is still on the way: the next moment is better shown once they are there. */
  get busy(): boolean {
    for (const { errands } of this.#players.values()) if (errands.busy) return true;
    return false;
  }

  /** How the shift's time goes by, for whatever on the floor moves with it. */
  get timing(): Timing {
    return this.#timing;
  }

  set timing(timing: Timing) {
    // Stopped on the way, what the last moment began still comes to its end.
    if (this.#timing.kind === "plays" && timing.kind === "stands") this.#ranOn = 0;
    this.#timing = timing;
    this.#timedAt = Date.now();
  }

  /** The instant on show, in the shift's own time. */
  get clock(): SceneClock {
    const now = Date.now();
    return clockAt(this.#timing, { now, passed: this.#timing.kind === "stands" ? this.#ranOn : now - this.#timedAt, reducedMotion: this.reducedMotion });
  }

  /** Where everyone sits at the moment shown, and what stands on the floor; null before there is one. */
  get plan(): FloorPlan | null {
    if (this.#stage === null) return null;
    const { width, depth } = this.#size;
    const room: Box = { minX: -width / 2, maxX: width / 2, minZ: -depth / 2, maxZ: depth / 2 };
    // The plan, the shelf and the bench line the wall, as far as the aisle.
    this.#plan ??= planOf(this.#stage, this.#places, room, [{ ...room, maxZ: room.minZ + ALONG_WALL }]);
    return this.#plan;
  }

  #newShows(): Shows {
    return new Shows({ figureOf: (agentId) => this.figureOf(agentId), satAt: (agentId) => this.#playerOf(agentId)?.satAt ?? null, deskOf: (deskId) => this.#desks.get(deskId), rolls: (deskId) => this.#rolls(deskId) });
  }

  #rolls(deskId: string): boolean {
    const desk = this.#desks.get(deskId);
    return desk !== undefined && this.#rolling.has(desk);
  }

  #playerOf(agentId: string): Player | undefined {
    const actor = this.#stage?.actors.find((candidate) => candidate.workerId === agentId);
    return actor === undefined ? undefined : this.#players.get(actor.figureId);
  }

  /** What is acted at the desks and the energy station from now on. `build` makes the room its dispensers need. */
  follow(activity: FloorActivity, words: SceneWords): void {
    this.#activity = activity;
    this.#words = words;
    this.#shows.follow(activity, words);
  }

  /** The figure of an agent in its chair, for whoever directs it there; undefined while it has none or is on its way. */
  figureOf(agentId: string): DirectedFigure | undefined {
    const player = this.#playerOf(agentId);
    const desk = player?.sits?.deskId;
    return desk === undefined || this.#rolls(desk) ? undefined : player?.robot.directed;
  }

  /**
   * Builds the room for a shift: its plan on the wall, and a place on the bench for everyone who
   * works it. A room built again, for more people, is looked at from where the last one was.
   */
  build(papers: readonly Paper[], cast: Cast, nameOf: (figure: Figure) => string): void {
    this.#shows.dispose();
    this.#shows = this.#newShows();
    this.#scene.add(this.#shows.group);
    if (this.#words !== null) this.#shows.follow(this.#activity, this.#words);
    const stood = this.#stage === null ? null : this.#whereAllStand();
    for (const part of this.#built) discard(part);
    for (const [id, desk] of this.#desks) this.#remove(id, desk);
    this.#players.clear();
    this.#stage = null;
    this.#plan = null;
    this.#coming.clear();
    this.#dismiss();
    this.#unwritten.clear();
    const board = boardSize(papers.length);
    const plan = board.width;
    const seats = benchWidth(cast.figures.length);
    const station = stationWidth(allowanceSizes(this.#activity));
    // The station has the right of the floor to itself, so no desk, figure or board comes between it and the person.
    // The plan hangs behind it, and where candidates are judged the desks keep clear of that too.
    const judged = this.#activity.competitions.size > 0 ? EDGE + plan + PLAN_GAP - 1 : 0;
    const beside = Math.max(station === 0 ? 0 : station + STATION_GAP, judged);
    const along = EDGE + plan + SHELF + seats + EDGE + 0.9;
    const height = board.height + OVER_BOARD;
    const roomy = along - beside - 1;
    const layoutAt = (widest: number) => {
      const { width: across, rows } = new DeskPlaces(cast.seating.places, 0, 0, { widest, roomy });
      const [width, depth] = [Math.max(along, across + beside + 1), FIRST_ROW + (rows - 1) * BETWEEN.rows + FRONT];
      return { widest, width, depth, far: Math.max(width / PICTURE, depth * VIEW.y + height * Math.hypot(VIEW.x, VIEW.z)) };
    };
    // The rows that let the camera stand nearest, so everyone is as large as can be.
    const { widest, width, depth } = [(roomy + WIDEST) / 2, WIDEST].map(layoutAt).reduce((best, layout) => (layout.far < best.far ? layout : best), layoutAt(roomy));
    this.#places = new DeskPlaces(cast.seating.places, -depth / 2 + FIRST_ROW, -depth / 2 + AISLE, { middle: -beside / 2, widest, roomy });
    this.#stood = stood;
    this.#resizeTo({ width, depth, height });
    // It stands no further out than the second row, so a long shift's empty rows do not come between it and the rest.
    const rows = Math.min(this.#places.rows, STATION_ROWS);
    this.#station = { x: width / 2 - EDGE - station, z: -depth / 2 + FIRST_ROW + (rows - 1) * BETWEEN.rows + FRONT - STATION_AT, width: station };
    const wall = -depth / 2 + WALL_AT;
    this.#room = new Room(this.#size, EDGE + plan + 0.2, width / 2 - EDGE - plan - SHELF / 2);
    this.#board = new Board(papers, board, this.palette);
    at(this.#board.group, width / 2 - EDGE - plan / 2, 0, wall + 0.16);
    this.#board.group.updateMatrixWorld(true);
    this.#bench = new Bench(cast.figures.length);
    this.#benchX = width / 2 - EDGE - plan - SHELF - seats / 2;
    at(this.#bench.group, this.#benchX, 0, -depth / 2 + BENCH_AT);
    this.#built = [this.#room.group, this.#board.group, this.#bench.group];
    cast.figures.forEach((figure, place) => {
      const robot = new Robot(figure, nameOf(figure));
      this.#players.set(figure.id, { figure, robot, errands: new Errands(robot), place, where: new Vector3(), sits: null, satAt: null });
      this.#built.push(robot.group);
    });
    this.#scene.add(...this.#built);
    for (const paper of papers) {
      const parts = this.#board.partsOf(paper.itemId);
      if (parts !== undefined) mark({ kind: "station", itemId: paper.itemId }, parts.face);
    }
    this.#light();
    this.#reach();
  }

  /**
   * Shows the floor at one moment: acted out from the moment before where `acted`, else as it stands.
   * In a room built again there is no moment before: everyone and every desk then moves from where it was.
   */
  show(moment: Stage, acted: boolean): void {
    const stood = acted && !this.reducedMotion ? this.#stood : null;
    this.#stood = null;
    // A desk nobody has brought into the room or sits at yet comes with whoever sits down there.
    const stage = stood === null ? moment : { ...moment, desks: moment.desks.filter(({ id }) => stood.desks.has(id) || moment.actors.some((actor) => actor.seat?.deskId === id)) };
    const before = stood === null ? this.#stage : beforeDesks(stage, stood.desks);
    this.#stage = stage;
    this.#plan = null;
    this.#ranOn = acted ? 0 : RUN_ON_MS;
    this.#papers = new Map(stage.papers.map((paper) => [paper.itemId, paper]));
    this.#room?.dim(stage.paused ? this.palette.paused : null);
    for (const actor of stage.actors) this.#name(actor);
    this.#frameRoom();
    if (!this.#moved && (!this.#opened || this.reducedMotion)) this.#openRoom();
    this.#opened = true;
    if (before === null || !acted || this.reducedMotion) {
      this.#settle(stage);
      return;
    }
    if (stood !== null) this.#moveIn(stood, before, stage);
    const trips = tripsBetween(before, stage);
    const handed = handedOn(before, stage);
    for (const [id, was] of handed) this.#handOn(was, id);
    const rolls = rolledIn(before, stage, handed);
    // A desk that is not in the room yet waits for whoever rolls it in, now or since an earlier moment.
    for (const desk of stage.desks) this.#stand(desk, [...rolls.values()].includes(desk) || this.#desks.get(desk.id)?.gone === true);
    const [hung, taken] = [[...trips.values()].flatMap((trip) => trip.hang), [...trips.values()].flatMap((trip) => trip.take)];
    for (const itemId of taken) this.#coming.add(itemId);
    this.#placePapers(hung, taken, stage.papers);
    const notes = this.#notesBetween(before, stage);
    this.#park();
    this.#actOut(before, stage, { trips, notes, rolls });
    this.#behind = true;
  }

  /** Has everyone do what brings them from one moment to the next. */
  #actOut(before: Stage, stage: Stage, { trips, notes, rolls }: Readonly<{ trips: ReturnType<typeof tripsBetween>; notes: ReadonlyMap<string, Notes>; rolls: ReturnType<typeof rolledIn> }>): void {
    // Those who leave go first, so whoever comes for them knows to wait.
    const leaving = new Set(stage.departures.filter((each) => !before.departures.some((known) => known.id === each.id)).map((each) => each.figureId));
    for (const actor of stage.actors.toSorted((left, right) => Number(leaving.has(right.figureId)) - Number(leaving.has(left.figureId)))) {
      const was = before.actors.find((candidate) => candidate.figureId === actor.figureId);
      const departure = stage.departures.find((each) => each.figureId === actor.figureId && !before.departures.some((known) => known.id === each.id));
      if (was !== undefined) this.#act(was, actor, { trip: trips.get(actor.figureId) ?? NO_TRIP, notes: notes.get(actor.figureId), departure, rolls: rolls.get(actor.figureId) });
    }
  }

  /** Lights the workshop for the moment it shows, on the person's own clock. */
  setTime(time: number): void {
    this.#room?.setTime(time);
    const sky = skyAt(time);
    this.container.style.background = skyBackground(sky);
    this.#lamps = sky.lamps;
    this.#ambient.color.copy(sky.above);
    this.#ambient.intensity = sky.ambient;
    this.#sun.color.copy(sky.light);
    this.#sun.intensity = sky.strength;
    this.#light();
  }

  /** Follows a change of theme. */
  repaint(palette: FloorPalette): void {
    this.palette = palette;
    if (this.#stage !== null) this.#refresh(this.#stage);
  }

  dispose(): void {
    cancelAnimationFrame(this.#frame);
    document.removeEventListener("visibilitychange", this.#look);
    this.#shows.dispose();
    this.#resize.disconnect();
    this.#renderer.domElement.removeEventListener("pointerdown", this.#press);
    this.#renderer.domElement.removeEventListener("pointerup", this.#release);
    this.#renderer.domElement.removeEventListener("pointermove", this.#drag);
    this.#renderer.domElement.removeEventListener("pointercancel", this.#cancel);
    this.#renderer.domElement.removeEventListener("wheel", this.#manual);
    this.#controls.dispose();
    this.#timer.dispose();
    discard(this.#scene);
    this.#sun.dispose();
    this.#renderer.dispose();
    this.#renderer.domElement.remove();
  }

  #light(): void {
    this.#room?.light(this.#lamps);
    for (const desk of this.#desks.values()) desk.light(this.#lamps);
  }

  /** Who a figure is in the shift just now: what a click on it opens, what it is there for, and whether it wears the cap. */
  #name(actor: Actor): void {
    const player = this.#players.get(actor.figureId);
    if (player === undefined) return;
    mark(actor.workerId === null ? null : { kind: "worker", workerId: actor.workerId }, player.robot.group, player.robot.body);
    player.robot.wearCap(actor.coordinates);
    player.robot.task(actor.role === null ? null : this.#titleOf(actor.role, actor));
    // Whoever looks into a screen has its back to the person, and its name there, so nothing hangs before the screens.
    player.robot.namedBehind = actor.seat?.side === SIDES.near;
  }

  /** Its role, with the number of its candidate, and its character when it has one. */
  #titleOf(role: WorkerRole, { number, character }: Actor): string {
    const title = this.palette.labels?.role(role, number) ?? `${role} ${number === null ? "" : String(number)}`.trim();
    const named = character === null ? "" : `${character.mark} ${character.name}`.trim();
    return character === null ? title : `${title} · ${named}`;
  }

  /** Hangs papers that stay on the board, and lays desks whose papers are not being carried back. */
  #placePapers(hung: readonly string[], taken: readonly string[], papers: readonly Paper[]): void {
    for (const paper of papers) if (!hung.includes(paper.itemId) && !taken.includes(paper.itemId)) this.#hang(paper.itemId);
    // A desk whose paper is being taken back to the board stands until it has been.
    for (const id of this.#desks.keys()) if (!hung.includes(id)) this.#lay(id);
  }

  /** Draws an item's paper on the board as it stands now. */
  #hang(itemId: string): void {
    const paper = this.#papers.get(itemId);
    const parts = this.#board?.partsOf(itemId);
    if (paper === undefined || parts === undefined) return;
    const [holder] = paper.holders;
    this.#board?.show(paper, holder === undefined ? null : (this.#players.get(holder)?.figure.colour ?? null), this.palette);
    mark(decisionPick([paper]), parts.note);
  }

  /** Pins up the notes of every decision waiting at this moment, but those somebody is still on the way to pin. */
  #park(): void {
    const ids = this.#stage?.decisionIds.filter((id) => !this.#unwritten.has(id)) ?? [];
    this.#board?.showParking(ids, (decisionId, note) => { mark({ kind: "decision", decisionId }, note); });
  }

  /** A decision's note is on the board: whoever brought it has pinned it. */
  #pin(decisionId: string): void {
    this.#unwritten.delete(decisionId);
    this.#park();
  }

  /** Gives a desk nobody sits at any more to another item, with nothing left on it. */
  #handOn(was: string, id: string): void {
    const desk = this.#desks.get(was);
    if (desk === undefined || this.#desks.has(id)) return;
    this.#desks.delete(was);
    this.#desks.set(id, desk);
    desk.empty(this.palette);
  }

  /** A desk of the moment, standing in its place or about to be rolled there, with a chair for everyone at it. */
  #stand(standing: StandingDesk, rolled = false): Desk {
    const { id, itemId, place } = standing;
    let desk = this.#desks.get(id);
    // A desk only ever grows, so a moment it was smaller at, such as one before it on a seek, has a new one.
    if (desk?.exceeds(standing) === true) {
      this.#remove(id, desk);
      desk = undefined;
    }
    const before = desk;
    if (desk === undefined) {
      desk = new Desk(id, itemId === null, this.palette);
      desk.light(this.#lamps);
      this.#desks.set(id, desk);
      this.#scene.add(desk.group);
    }
    this.#placed.set(id, place);
    desk.fit(standing);
    const number = itemId === null ? undefined : this.#papers.get(itemId)?.number;
    desk.sign(number === undefined ? null : (this.palette.labels?.item(number) ?? String(number)));
    mark(itemId === null ? { kind: "worker", workerId: LEAD_DESK } : { kind: "station", itemId }, desk.group, ...desk.screens);
    if (rolled) return desk;
    const { x, z } = this.#places.at(place);
    if (before === undefined) desk.push(x, z, 0);
    desk.place(x, z);
    desk.bring(true);
    return desk;
  }

  /** Lays a desk's item on it as it stands now, but a paper still on its way; a desk nobody needs any more goes. */
  #lay(deskId: string): void {
    const desk = this.#desks.get(deskId);
    if (desk === undefined) return;
    if (this.#stage?.desks.some((standing) => standing.id === deskId) !== true) {
      desk.show(null, this.palette);
      desk.bring(false);
      return;
    }
    const known = this.#coming.has(deskId) ? undefined : this.#papers.get(deskId);
    // With nobody on it, and nobody who left it there, the paper hangs on the board.
    const paper = known !== undefined && (known.holders.length > 0 || known.left !== null) ? known : undefined;
    desk.show(paper ?? null, this.palette);
    mark(paper === undefined ? null : decisionPick([paper]), desk.bubble, desk.speech);
  }

  #refresh(stage: Stage): void {
    for (const paper of stage.papers) this.#hang(paper.itemId);
    for (const id of this.#desks.keys()) this.#lay(id);
    this.#park();
    this.#behind = false;
  }

  /** Puts everyone where they are at this moment, with no walking. */
  #settle(stage: Stage): void {
    for (const burst of this.#bursts) discard(burst.group);
    this.#bursts = [];
    // A jump drops every errand on the way, so nobody waits on a paper or a note any more.
    this.#coming.clear();
    this.#dismiss();
    this.#unwritten.clear();
    this.#rolling.clear();
    const standing = new Set(stage.desks.map((desk) => desk.id));
    for (const [id, desk] of this.#desks) if (!standing.has(id)) this.#remove(id, desk);
    for (const each of stage.desks) {
      const desk = this.#stand(each);
      desk.clear();
      const { x, z } = this.#places.at(each.place);
      desk.place(x, z, true);
    }
    for (const actor of stage.actors) {
      const player = this.#players.get(actor.figureId);
      if (player === undefined) continue;
      const spot = this.#spotOf(actor, player);
      player.robot.release();
      player.robot.say(null);
      player.errands.jump(spot);
      player.where = spot.at;
      player.sits = null;
      this.#take(player, actor.seat);
      player.satAt = null;
    }
    this.#refresh(stage);
  }

  /** Where everyone is just now, and every desk that has come into the room. */
  #whereAllStand(): Stood {
    const spotOf = ({ position, rotation }: Object3D) => ({ at: position.clone(), facing: rotation.y });
    return {
      desks: new Map([...this.#desks].filter(([, desk]) => !desk.gone).map(([id, desk]) => [id, spotOf(desk.group)])),
      figures: new Map([...this.#players].map(([id, { robot, sits }]) => [id, { ...spotOf(robot.group), seated: robot.seated, sits }])),
    };
  }

  /** Gives the room its size. It grows from the corner the plan hangs in, and the view goes along, so what stands there is seen to stay. */
  #resizeTo(size: { readonly width: number; readonly depth: number; readonly height: number }): void {
    const shift = new Vector3((size.width - this.#size.width) / 2, 0, (this.#size.depth - size.depth) / 2);
    this.#size = size;
    for (const { at } of [...(this.#stood?.desks.values() ?? []), ...(this.#stood?.figures.values() ?? [])]) at.add(shift);
    this.#camera.position.add(shift);
    this.#controls.target.add(shift);
  }

  /**
   * Puts everyone and every desk back where they were in the last room, on the way to their places at
   * `before` in this one. Whoever has another place at `stage` sets out for that from there instead.
   */
  #moveIn(stood: Stood, before: Stage, stage: Stage): void {
    this.#settle(before);
    for (const { id, place } of before.desks) {
      const [desk, from, to] = [this.#desks.get(id), stood.desks.get(id), this.#places.at(place)];
      if (desk === undefined || from === undefined || Math.hypot(from.at.x - to.x, from.at.z - to.z) < STANDS) continue;
      desk.push(from.at.x, from.at.z, from.facing);
      desk.place(to.x, to.z);
      this.#rolling.set(desk, to);
    }
    for (const [index, actor] of before.actors.entries()) {
      const [player, from] = [this.#players.get(actor.figureId), stood.figures.get(actor.figureId)];
      if (player === undefined || from === undefined) continue;
      player.robot.group.position.copy(from.at);
      player.robot.group.rotation.y = from.facing;
      if (from.seated && sameChair(from.sits, actor.seat)) {
        player.errands.settle(this.#spotOf(actor, player));
        continue;
      }
      this.#take(player, null);
      player.where = from.at;
      if (sameChair(actor.seat, stage.actors[index]?.seat ?? null)) this.#sitDown(player, actor, []);
    }
  }

  /** Takes everyone who sits at a desk on its way along on their chairs, until it stands. */
  #ride(): void {
    for (const [desk, to] of this.#rolling) {
      const left = desk.group.position.clone().sub(new Vector3(to.x, 0, to.z));
      if (left.length() < STANDS) {
        left.setScalar(0);
        this.#rolling.delete(desk);
        this.#seated += 1;
      }
      for (const { robot, sits } of this.#players.values()) if (sits !== null && robot.seated && this.#desks.get(sits.deskId) === desk) robot.group.position.copy(this.#seatAt(sits)).add(left);
    }
  }

  #remove(id: string, desk: Desk): void {
    discard(desk.group);
    this.#rolling.delete(desk);
    this.#desks.delete(id);
    this.#placed.delete(id);
  }

  /** Sends every stretcher away at once. */
  #dismiss(): void {
    for (const { crew } of this.#crews) discard(crew.group);
    this.#crews = [];
  }

  /** Sits a figure on a chair, or has it get up from the one it has. */
  #take(player: Player, seat: DeskSeat | null): void {
    if (player.sits !== null && !sameChair(player.sits, seat)) this.#desks.get(player.sits.deskId)?.seat(player.sits, null);
    if (player.sits !== null && seat === null) player.robot.release();
    player.sits = seat;
    player.satAt = seat === null ? null : this.clock.at;
    this.#seated += 1;
    if (seat !== null) this.#desks.get(seat.deskId)?.seat(seat, player.figure.colour);
  }

  #chairAt(seat: DeskSeat): ChairSpot {
    return this.#places.chair(this.#placeOf(seat.deskId), seat);
  }

  #seatAt(seat: DeskSeat): Vector3 {
    const { x, z } = this.#chairAt(seat);
    return new Vector3(x, SITS, z);
  }

  /** Behind a chair, on the way along its row. */
  #behindSeat(seat: DeskSeat): Vector3 {
    const { x, z } = this.#places.behind(this.#placeOf(seat.deskId), seat);
    return new Vector3(x, 0, z);
  }

  /** The place a desk stands in, or stood in until a moment ago. */
  #placeOf(deskId: string): number {
    return this.#placed.get(deskId) ?? 0;
  }

  #benchAt(seat: number): Vector3 {
    return new Vector3(this.#benchX + (this.#bench?.along(seat) ?? 0), SITS, -this.#size.depth / 2 + BENCH_AT + 0.05);
  }

  #atBoard(itemId: string): Vector3 {
    const paper = this.#board?.placeOf(itemId) ?? new Vector3();
    return new Vector3(paper.x - 0.25, 0, -this.#size.depth / 2 + WALL_AT + AT_BOARD);
  }

  get #aisle(): number {
    return -this.#size.depth / 2 + AISLE;
  }

  /** Where desks come into the room and leave it. */
  get #door(): Vector3 {
    return new Vector3(this.#size.width / 2 - 0.6, 0, this.#aisle);
  }

  /** Where a figure is at a moment, and what it does there: a reviewer reads its paper, everyone else at work types. */
  #spotOf(actor: Actor, player: Player): Spot {
    let pose: Pose = actor.reads ? POSES.read : POSES.type;
    if (actor.waits) pose = POSES.wait;
    if (actor.asleep) pose = POSES.sleep;
    const { seat } = actor;
    return { at: seat === null ? this.#benchAt(player.place) : this.#seatAt(seat), facing: seat === null ? FACING_PERSON : this.#chairAt(seat).facing, pose, holds: pose === POSES.read };
  }

  /** The way between two places, round the desks and not through them. */
  #way(from: Vector3, to: Vector3): readonly Vector3[] {
    return this.#places.way(from, to).map(({ x, z }) => new Vector3(x, 0, z));
  }

  /** Where the decisions board is reached from, at the distance anyone stands from the wall. */
  #atParking(): Vector3 {
    const board = this.#board?.parkingPoint() ?? new Vector3();
    return new Vector3(board.x + 0.34, 0, board.z + 0.93);
  }

  /**
   * Every decision parked since the moment before, as the notes each figure brings to the board. Those
   * who bring one stand side by side there; a decision nobody at a desk can bring is pinned at once.
   */
  #notesBetween(before: Stage, now: Stage): ReadonlyMap<string, Notes> {
    const known = new Set(before.decisionIds);
    const byNoter = new Map<string, string[]>();
    for (const decisionId of now.decisionIds) {
      const noter = now.notedBy.get(decisionId);
      if (known.has(decisionId) || noter === undefined || !this.#players.has(noter)) continue;
      byNoter.set(noter, [...(byNoter.get(noter) ?? []), decisionId]);
      this.#unwritten.add(decisionId);
    }
    const places = sideBySide(this.#atParking(), byNoter.size);
    return new Map([...byNoter].map(([noter, decisionIds], index) => [noter, { decisionIds, at: places[index] ?? this.#atParking() }]));
  }

  /** Walks a figure the way round the desks to a place, pushing a desk when one is given; a figure already there stays put. */
  #go(player: Player, to: Vector3, desk: Desk | null = null): void {
    if (desk === null && player.where.distanceTo(to) < THERE) return;
    player.errands.walk(this.#way(player.where, to), desk);
    player.where = to;
  }

  /**
   * What a figure does about a change: stamps and hangs up the papers it closes, gets up from its
   * chair, rolls a new desk in, fetches the item's paper, pins up the decisions it parked, and sits
   * down where it belongs now.
   */
  #act(was: Actor, now: Actor, { trip, notes, departure, rolls }: Cue): void {
    const player = this.#players.get(now.figureId);
    if (player === undefined) return;
    if (departure !== undefined) {
      this.#dropOut(player, departure, was.seat !== null);
      if (now.seat === null) {
        player.errands.settle(this.#spotOf(now, player));
        return;
      }
    }
    const moves = departure !== undefined || !sameChair(was.seat, now.seat);
    if (!moves && trip.hang.length === 0 && trip.take.length === 0 && notes === undefined) {
      this.#stay(player, was, now);
      return;
    }
    for (const itemId of trip.hang) this.#hangUp(player, was, itemId, trip.stamp.includes(itemId));
    if (moves) player.errands.act(POSES.stand, 0.05, () => { this.#take(player, null); });
    if (moves && now.seat !== null) this.#waitForCrew(player, now.seat);
    if (rolls !== undefined) this.#rollIn(player, rolls);
    for (const itemId of trip.take) this.#takeDown(player, itemId);
    if (notes !== undefined) this.#pinUp(player, notes);
    this.#sitDown(player, now, trip.take);
  }

  /** It has nothing to fetch or bring: it takes the pose of the moment. */
  #stay(player: Player, was: Actor, now: Actor): void {
    if (was.asleep !== now.asleep || was.reads !== now.reads || was.waits !== now.waits || player.errands.busy) player.errands.settle(this.#spotOf(now, player));
  }

  /** Goes to its chair or the bench, and lays the papers it `brought` on their desks. */
  #sitDown(player: Player, now: Actor, brought: readonly string[]): void {
    const { robot, errands } = player;
    const spot = this.#spotOf(now, player);
    const walks = player.where.distanceTo(spot.at) >= THERE;
    this.#go(player, spot.at);
    errands.act(walks ? POSES.stand : spot.pose, walks ? 0.05 : 0, () => {
      robot.carry(false);
      this.#take(player, now.seat);
      for (const itemId of brought) {
        this.#coming.delete(itemId);
        this.#lay(itemId);
      }
    });
    errands.settle(spot);
  }

  /** Takes an item's paper from its desk and hangs it back on the board, stamped first when the coordinator closes it there. */
  #hangUp(player: Player, was: Actor, itemId: string, stamps: boolean): void {
    const { robot, errands } = player;
    const { seat } = was;
    if (seat?.deskId === itemId) {
      if (stamps && player.where.distanceTo(this.#seatAt(seat)) < THERE) errands.act(POSES.stamp, BEATS.stamp, () => undefined, this.#chairAt(seat).facing);
    } else if (this.#desks.has(itemId)) {
      const beside = this.#behindSeat({ deskId: itemId, side: SIDES.near, index: 0, since: 0 });
      this.#go(player, beside);
      errands.act(POSES.reach, BEATS.hand, () => undefined, FACING_WALL);
    }
    errands.act(POSES.stand, 0.1, () => {
      robot.carry(true);
      this.#lay(itemId);
    });
    this.#go(player, this.#atBoard(itemId));
    errands.act(POSES.reach, 0.55, () => { this.#close(itemId, robot); }, FACING_WALL);
  }

  /** Rolls a desk in through the door to its place. */
  #rollIn(player: Player, standing: StandingDesk): void {
    const { errands } = player;
    const desk = this.#desks.get(standing.id);
    if (desk === undefined) return;
    this.#go(player, this.#door);
    errands.act(POSES.stand, 0.1, () => {
      desk.push(this.#door.x - 1, this.#door.z, -Math.PI / 2);
      desk.bring(true);
    });
    const { x, z } = this.#places.at(standing.place);
    const seat = this.#places.chair(standing.place, { side: SIDES.near, index: 0 });
    this.#go(player, new Vector3(seat.x, SITS, seat.z), desk);
    errands.act(POSES.stand, 0.15, () => { desk.place(x, z); });
  }

  /** Stays in the aisle while a stretcher still carries somebody off from the desk. */
  #waitForCrew(player: Player, seat: DeskSeat): void {
    const cleared = (): boolean => this.#crews.every((each) => each.deskId !== seat.deskId || each.crew.gone);
    if (cleared()) return;
    const { x } = this.#behindSeat(seat);
    this.#go(player, new Vector3(x, 0, this.#aisle));
    player.errands.wait({ pose: POSES.stand, until: cleared, longest: Math.max(0, ...this.#crews.map(({ crew }) => crew.comesWithin)) + Crew.leavesWithin });
  }

  /** Takes a paper from the board. */
  #takeDown(player: Player, itemId: string): void {
    const { robot, errands } = player;
    this.#go(player, this.#atBoard(itemId));
    errands.act(POSES.reach, 0.5, () => {
      robot.carry(true);
      this.#hang(itemId);
    }, FACING_WALL);
  }

  /**
   * Somebody leaves its item before it is done. Taken off by the person, it gets up and walks to the
   * bench. Otherwise it is unwell: it shows why, goes limp, and is carried off on a stretcher, and comes
   * back to the bench once it has rested. The paper stays on the item's desk either way. One that joined
   * and left within one change was not `seated` yet: it comes to its chair first.
   */
  #dropOut(player: Player, { reason, chair, itemId }: Departure, seated: boolean): void {
    if (!this.#desks.has(itemId)) return;
    const { robot, errands } = player;
    const seat: DeskSeat = { ...chair, deskId: itemId, since: 0 };
    const { facing } = this.#chairAt(seat);
    if (!seated) {
      this.#go(player, this.#seatAt(seat));
      errands.act(POSES.type, 0.6, () => { this.#take(player, seat); }, facing);
    }
    const word = this.palette.labels?.left[reason] ?? null;
    const bench = this.#benchAt(player.place);
    errands.act(POSES.wait, 0.1, () => { robot.say(word); }, facing);
    if (reason === LEAVE_REASONS.takenOff) {
      errands.act(POSES.stand, 0.5, () => { this.#take(player, null); });
      this.#go(player, bench);
      errands.act(POSES.stand, 0.2, () => { robot.say(null); });
      return;
    }
    for (const { pose, seconds } of LEAVING[reason]) errands.act(pose, seconds, () => undefined, facing);
    const beside = this.#behindSeat(seat);
    const crew = new Crew(robot, [this.#door, ...this.#way(this.#door, beside)], this.#crews.filter((each) => !each.crew.gone).length * NEXT_CREW);
    this.#crews.push({ crew, deskId: itemId });
    this.#scene.add(crew.group);
    errands.act(POSES.slump, 0.1, () => {
      this.#take(player, null);
      crew.call();
    }, facing);
    errands.wait({ pose: POSES.slump, facing, until: () => crew.here, longest: crew.comesWithin });
    errands.wait({ pose: POSES.lie, until: () => crew.gone, longest: Crew.leavesWithin });
    errands.act(POSES.lie, REST, () => {
      robot.group.rotation.set(0, 0, 0, "XYZ");
      robot.group.position.copy(this.#door);
      robot.enter();
    });
    player.where = this.#door;
    this.#go(player, bench);
    errands.act(POSES.stand, 0.2, () => { robot.say(null); });
  }

  /** Walks to the decisions board and pins each decision's note up, one after another. */
  #pinUp(player: Player, { decisionIds, at }: Notes): void {
    this.#go(player, at);
    for (const decisionId of decisionIds) {
      player.errands.act(POSES.write, BEATS.write * 0.38, () => { this.#pin(decisionId); }, FACING_WALL);
      player.errands.act(POSES.write, BEATS.write * 0.62, () => undefined, FACING_WALL);
    }
  }

  /** Hangs a paper back up, and cheers when it is done. */
  #close(itemId: string, robot: Robot): void {
    robot.carry(false);
    this.#hang(itemId);
    if (this.#board === null || this.#papers.get(itemId)?.state !== STATION_STATES.done) return;
    const { middle, width } = this.#board.spread;
    const allDone = [...this.#papers.values()].every((paper) => paper.state === STATION_STATES.done);
    const burst = allDone ? new Burst(middle, width, CHEERS.plan) : new Burst(this.#board.placeOf(itemId), 0, CHEERS.item);
    this.#bursts.push(burst);
    this.#scene.add(burst.group);
  }

  /** Where something happens just now: everyone on the way or in a scene, and each crew with whom it carries. */
  *#action(): Generator<Vector3> {
    for (const { robot, errands } of this.#players.values()) if (errands.busy || robot.engaged) yield robot.group.position;
    for (const { crew } of this.#crews) yield crew.group.position;
  }

  /** The scenes at the desks and the energy station, at the instant on screen. */
  #play(): void {
    const { plan, clock } = this;
    if (plan === null) return;
    for (const { robot } of this.#players.values()) robot.eases = !clock.still;
    this.#shows.show({ plan, clock, timing: this.#timing, seated: this.#seated, station: this.#station });
  }

  #fit(): void {
    const width = Math.max(1, this.container.clientWidth);
    const height = Math.max(1, this.container.clientHeight);
    this.#renderer.setSize(width, height);
    this.#camera.aspect = width / height;
    this.#camera.updateProjectionMatrix();
    this.#reach();
    if (!this.#moved) this.#openRoom();
  }

  /** How far out the floor is in use just now: to the front row anybody has a desk in, and to the energy station. */
  get #front(): number {
    const rows = (this.#stage?.desks ?? []).map(({ place }) => this.#places.at(place).z + FRONT);
    const station = this.#station.width === 0 ? [] : [this.#station.z + STATION_AT];
    return Math.max(-this.#size.depth / 2 + FIRST_ROW + FRONT, ...rows, ...station);
  }

  /** Where the camera stands, as near as still shows all of the floor from the wall to `front`, and the point it looks at. */
  #viewOf(front: number): { readonly eye: Vector3; readonly middle: Vector3; readonly distance: number } {
    const { width, depth, height } = this.#size;
    const half = Math.tan((FIELD_OF_VIEW * Math.PI) / 360) * SPARE_ROOM;
    const middle = new Vector3(0, height * 0.3, (front - depth / 2) / 2);
    // How far back each corner asks for, seen along the line the camera looks down.
    const [right, up] = [new Vector3(0, 1, 0).cross(VIEW).normalize(), new Vector3()];
    up.crossVectors(VIEW, right);
    const tall = this.#activity.competitions.size > 0 ? Math.max(height, BOARD.middle + BOARD.height / 2) : height;
    const corners = [-1, 1].flatMap((side) => [new Vector3((side * width) / 2, -0.4, front), new Vector3((side * width) / 2, tall, -depth / 2)]);
    const distance = Math.max(...corners.map((corner) => {
      const from = corner.sub(middle);
      return from.dot(VIEW) + Math.max(Math.abs(from.dot(right)) / (half * this.#camera.aspect), Math.abs(from.dot(up)) / half);
    }));
    return { eye: middle.clone().addScaledVector(VIEW, distance), middle, distance };
  }

  /** The view of the room follows how far out it is in use. */
  #frameRoom(): void {
    const { eye, middle } = this.#viewOf(this.#front);
    this.#director.frame(eye, middle);
  }

  /** Goes to the view of the room at once. */
  #openRoom(): void {
    this.#frameRoom();
    this.#director.reset();
  }

  /** Lights all of the room, and lets the person step back as far as shows it whole. */
  #reach(): void {
    const { width, depth } = this.#size;
    this.#controls.maxDistance = this.#viewOf(depth / 2).distance * 1.8;
    const reach = Math.hypot(width, depth) / 2 + 2;
    this.#sun.position.set(-reach * 0.5, reach * 1.2, reach * 0.8);
    Object.assign(this.#sun.shadow.camera, { left: -reach, right: reach, top: reach, bottom: -reach, near: 0.5, far: reach * 4 });
    this.#sun.shadow.camera.updateProjectionMatrix();
  }

  readonly #manual = (): void => {
    this.#moved = true;
    if (this.#following) this.onManualCamera?.();
    this.#following = false;
  };

  readonly #cancel = (): void => {
    this.#pressedAt = null;
  };

  readonly #drag = (event: PointerEvent): void => {
    if (this.#pressedAt === null || this.#pressedAt.distanceTo(new Vector2(event.clientX, event.clientY)) <= CLICK_SLOP_PX) return;
    this.#manual();
    this.#cancel();
  };

  readonly #press = (event: PointerEvent): void => {
    if (this.#pressedAt !== null) {
      this.#manual();
      this.#cancel();
      return;
    }
    this.#pressedAt = new Vector2(event.clientX, event.clientY);
  };

  /** A release close to where the press began picks what is under it; the camera's own drag does not. */
  readonly #release = (event: PointerEvent): void => {
    const pressed = this.#pressedAt;
    this.#pressedAt = null;
    if (pressed === null || pressed.distanceTo(new Vector2(event.clientX, event.clientY)) > CLICK_SLOP_PX) return;
    this.#pick(event);
  };

  #pick(event: PointerEvent): void {
    const bounds = this.#renderer.domElement.getBoundingClientRect();
    const pointer = new Vector2(((event.clientX - bounds.left) / bounds.width) * 2 - 1, -((event.clientY - bounds.top) / bounds.height) * 2 + 1);
    this.#raycaster.setFromCamera(pointer, this.#camera);
    for (const hit of this.#raycaster.intersectObjects(this.#scene.children, true)) {
      const pick = pickOf(hit.object);
      if (pick !== undefined && isShown(hit.object)) {
        this.onPick(pick);
        return;
      }
    }
  }

  /** Nothing is drawn while nobody can see it. */
  readonly #look = (): void => {
    cancelAnimationFrame(this.#frame);
    if (!document.hidden) this.#loop();
  };

  readonly #loop = (): void => {
    if (document.hidden) return;
    this.#frame = requestAnimationFrame(this.#loop);
    this.#timer.update();
    this.#live();
    this.#play();
    for (const { robot, sits } of this.#players.values()) if (robot.seated && sits !== null) this.#desks.get(sits.deskId)?.face(sits, robot.group.rotation.y);
    this.#controls.update();
    arrange([...this.#players.values()].map(({ robot }) => robot.plate), this.#camera, this.container.clientHeight, this.reducedMotion ? null : this.#timer.getDelta());
    this.#renderer.render(this.#scene, this.#camera);
  };

  /** Moves the figures, desks, crews and bursts on by one frame, unless motion is reduced. */
  #live(): void {
    if (this.reducedMotion) return;
    const passed = Math.min(this.#timer.getDelta(), LONGEST_FRAME);
    const time = this.#timer.getElapsed();
    if (!this.busy) this.#ranOn = Math.min(RUN_ON_MS, this.#ranOn + passed * SECOND_MS);
    for (const { robot, errands } of this.#players.values()) {
      errands.live(passed, this.pace);
      robot.live(time, passed);
    }
    for (const [id, desk] of this.#desks) {
      desk.live(time, passed * this.pace);
      if (desk.gone && this.#stage?.desks.some((standing) => standing.id === id) !== true) this.#remove(id, desk);
    }
    this.#ride();
    for (const { crew } of this.#crews) crew.live(time, passed, this.pace);
    this.#crews = this.#crews.filter(({ crew }) => {
      if (!crew.gone) return true;
      discard(crew.group);
      return false;
    });
    if (this.#pressedAt === null && (this.#following || !this.#moved)) this.#director.follow(this.#following ? this.#action() : [], passed, this.#camera.aspect);
    this.#bursts = this.#bursts.filter((burst) => {
      if (burst.live(passed)) return true;
      discard(burst.group);
      return false;
    });
    if (this.#behind && !this.busy && this.#stage !== null) this.#refresh(this.#stage);
  }
}
