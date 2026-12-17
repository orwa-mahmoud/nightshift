import { AmbientLight, DirectionalLight, type Material, Mesh, MeshBasicMaterial, MeshStandardMaterial, type Object3D, PCFShadowMap, PerspectiveCamera, Raycaster, Scene, Sprite, Timer, Vector2, Vector3, WebGLRenderer } from "three";
import { OrbitControls } from "three/examples/jsm/controls/OrbitControls.js";
import type { Cast, Figure } from "./cast";
import { type Delivery, facingTo, type HandIn, lineOf, lineUp, sideBySide } from "./choreography";
import { STATION_STATES } from "./replay";
import { Bench, benchWidth, SEAT_HEIGHT } from "./scene/bench";
import { Board } from "./scene/board";
import { Burst } from "./scene/burst";
import { Director } from "./scene/director";
import { Desk, SEAT, SEAT_FACING } from "./scene/desk";
import { Errands, type Spot } from "./scene/errands";
import type { FloorPalette } from "./scene/palette";
import { type Pose, POSES, Robot } from "./scene/robot";
import { Room, WALL_AT } from "./scene/room";
import { at } from "./scene/shapes";
import { skyAt, skyBackground } from "./scene/sky";
import { LEAVE_REASONS, type LeaveReason } from "@contracts/timeline";
import { Crew } from "./scene/crew";
import type { Actor, Departure, Paper, Stage } from "./stage";

export type { FloorPalette } from "./scene/palette";

/** What a click on the floor landed on. */
export type FloorPick = { readonly kind: "station"; readonly itemId: string } | { readonly kind: "worker"; readonly workerId: string } | { readonly kind: "decision"; readonly decisionId: string };

const FIELD_OF_VIEW = 32;
/** Where the camera looks from, as a direction from the middle of the room. */
const VIEW = new Vector3(0.1, 0.52, 1).normalize();
const SHADOW_SIZE = 2048;
/** The longest step one frame takes, so a window that slept does not jump. */
const LONGEST_FRAME = 0.1;
/** A press that moves less than this many pixels is a click; more is a drag of the camera. */
const CLICK_SLOP_PX = 5;

/** The room's plan: the board and the bench along the back wall, an aisle, then the desks in rows. */
const DESKS_PER_ROW = 4;
const DESK_SPACE = { x: 3.8, z: 3.1 } as const;
const AISLE = 2.35;
const FIRST_ROW = 4.15;
const FRONT = 2;
const EDGE = 0.6;
const SHELF = 2.5;
const BENCH_AT = 0.95;
/** How far before the wall somebody stands to reach a paper. */
const AT_BOARD = 0.85;
/** A longer plan hangs on a larger board, in a higher room. */
const boardSize = (papers: number): { readonly width: number; readonly height: number } => {
  if (papers <= 6) return { width: 6.2, height: 2.75 };
  return papers <= 15 ? { width: 7.6, height: 3.1 } : { width: 10.5, height: 4.4 };
};
const OVER_BOARD = 1.3;
const SITS = SEAT_HEIGHT - 0.21;
const FACING_PERSON = 0;
const FACING_WALL = Math.PI;
/** How far the line of figures bringing papers back stands off the walkway, toward the next desk. */
const LINE_SIDE = 0.79;
/** Closer than this, a figure is already where it is going. */
const THERE = 0.05;

/** How long each beat lasts, in seconds of an ordinary walk: long enough to be seen and read. */
const BEATS = {
  /** Handing a paper over. */
  hand: 0.45,
  /** Whoever takes a paper over reads it before the one who brought it goes. */
  read: 1.6,
  /** The next in line lets the one before it walk off first. */
  clear: 0.6,
  /** The coordinator stamps an item it closes, at its desk, before it hangs it up. */
  stamp: 0.8,
  /** Pinning a decision's note on the decisions board. */
  write: 1.1,
  /** The longest anyone waits on somebody else, for each one ahead of it, before it goes on regardless. */
  patience: 9,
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
/** The longest anyone waits for the stretcher, and then for it to be carried off. */
const CARE_PATIENCE = { comes: 9, leaves: 12 } as const;
/** One crew sets off this long after the one before it, so several are each seen. */
const NEXT_CREW = 1.1;
/** How long somebody carried off rests before it comes back to the bench. */
const REST = 2.2;

/** Narrows to a mesh with its declared geometry and material types; `instanceof` alone gives `any` for both. */
const isMesh = (node: Object3D): node is Mesh => node instanceof Mesh;

const letGo = (material: Material | Material[]): void => {
  for (const one of Array.isArray(material) ? material : [material]) {
    if (one instanceof MeshStandardMaterial || one instanceof MeshBasicMaterial) one.map?.dispose();
    one.dispose();
  }
};

/** Frees what a part of the scene holds on the graphics card. */
const disposeAll = (root: Object3D): void => {
  root.traverse((node) => {
    if (isMesh(node)) {
      node.geometry.dispose();
      letGo(node.material);
    }
    if (node instanceof Sprite) {
      node.material.map?.dispose();
      node.material.dispose();
    }
  });
};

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

/** One figure with its desk and what it has to do. */
interface Player {
  readonly figure: Figure;
  readonly robot: Robot;
  readonly desk: Desk;
  readonly errands: Errands;
  readonly seat: number;
  /** Where its errands leave it, so the next one starts there. */
  where: Vector3;
}

/** What a figure has to fetch and bring when the floor changes. */
interface Trip {
  /** Papers to hang back on the board, ticked when they are done. */
  readonly hang: string[];
  /** Papers to take from the board. */
  readonly take: string[];
  /** Of the papers it hangs, those it closes as the coordinator: it stamps them first. */
  readonly stamp: string[];
  /** Papers to bring to another figure. */
  readonly give: Delivery[];
  /** Figures to get a paper from. */
  readonly receive: string[];
  /** Papers to take up from the desk of somebody who left. */
  readonly pickUp: { readonly itemId: string; readonly from: string; readonly slot: number }[];
}

const NO_TRIP: Trip = { hang: [], take: [], stamp: [], give: [], receive: [], pickUp: [] };

/** Decisions one figure brings to the decisions board, and where it stands to pin them. */
interface Notes {
  readonly decisionIds: readonly string[];
  readonly at: Vector3;
}

/** Everything one figure has to act out for a change. */
interface Cue {
  readonly trip: Trip | undefined;
  /** Somebody brings it a paper or it fetches one, so its desk shows the papers once they change hands. */
  readonly waited: boolean;
  /** The line at each desk papers are brought to. */
  readonly handIns: ReadonlyMap<string, HandIn>;
  /** The papers brought to its own desk in this change, to read as they come. */
  readonly brought: readonly Delivery[];
  readonly notes: Notes | undefined;
  /** It left its item before it was done. */
  readonly departure: Departure | undefined;
}

/** Writes down what each figure has to do, under the figure. */
class Trips {
  readonly all = new Map<string, Trip>();
  readonly #coordinator: string | undefined;

  constructor(private readonly before: Stage, private readonly now: Stage) {
    this.#coordinator = now.actors.find((actor) => actor.coordinates)?.figureId;
  }

  #of(figureId: string): Trip {
    const trip = this.all.get(figureId) ?? { hang: [], take: [], stamp: [], give: [], receive: [], pickUp: [] };
    this.all.set(figureId, trip);
    return trip;
  }

  /** The place somebody left the paper at before it was done, in this change or an earlier one. */
  #desertion(was: Paper): Paper["left"] {
    const left = this.now.departures.findLast((each) => each.itemId === was.itemId && !this.before.departures.some((known) => known.id === each.id));
    return was.left ?? left ?? null;
  }

  /** What becomes of one item's paper between the two moments. */
  follow(was: Paper, paper: Paper): void {
    // A paper left on a desk lies there until somebody takes the item over.
    if (paper.left !== null) return;
    const deserted = this.#desertion(was);
    if (paper.holders.length === 0) this.#handBack(was, paper);
    else if (deserted !== null) this.#takeOver(was, paper, deserted);
    else this.#changeHands(was, paper);
  }

  /** Nobody has it any more: the last who did hangs it up, and the coordinator stamps the ones it closes itself. */
  #handBack(was: Paper, paper: Paper): void {
    const closes = isClosed(paper) && !isClosed(was);
    const by = was.holders.at(-1) ?? (closes ? this.#coordinator : undefined);
    if (by === undefined) return;
    this.#of(by).hang.push(paper.itemId);
    if (closes && by === this.#coordinator) this.#of(by).stamp.push(paper.itemId);
  }

  #takeOver(was: Paper, paper: Paper, deserted: NonNullable<Paper["left"]>): void {
    const successors = paper.holders.filter((id) => !was.holders.includes(id) || id === deserted.figureId);
    for (const figureId of successors) this.#of(figureId).pickUp.push({ itemId: paper.itemId, from: deserted.figureId, slot: deserted.slot });
  }

  #changeHands(was: Paper, paper: Paper): void {
    const from = was.holders.find((id) => !paper.holders.includes(id)) ?? was.holders[0];
    const helped = this.before.actors.some((actor) => actor.figureId === from && !actor.coordinates);
    for (const figureId of paper.holders.filter((id) => !was.holders.includes(id))) {
      if (from === undefined) this.#of(figureId).take.push(paper.itemId);
      // A helper brings the paper back to the coordinator; everyone else goes to get theirs.
      else if (helped && figureId === this.#coordinator) this.#of(from).give.push({ from, to: figureId, itemId: paper.itemId });
      else this.#of(figureId).receive.push(from);
    }
  }
}

/** Every change of hands between two moments, as what each figure has to do about it. */
const tripsBetween = (before: Stage, now: Stage): ReadonlyMap<string, Trip> => {
  const trips = new Trips(before, now);
  const previous = new Map(before.papers.map((paper) => [paper.itemId, paper]));
  for (const paper of now.papers) {
    const was = previous.get(paper.itemId);
    if (was !== undefined) trips.follow(was, paper);
  }
  return trips.all;
};

/**
 * The shift floor in 3D, as a workshop. The plan hangs on the wall, a paper for each item. Everyone
 * who works the shift waits on the bench, asleep, in the colour of its model; whoever is called
 * brings its desk, gets its paper, works, and goes back to tick it. It draws the `Stage` it is
 * given and reports clicks; it decides nothing.
 */
export class FloorScene {
  /** How fast everyone moves; 1 is their ordinary walk. */
  pace = 1;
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
  readonly #ambient = new AmbientLight(0xffffff, 1);
  readonly #sun = new DirectionalLight(0xffffff, 1);
  readonly #players = new Map<string, Player>();
  readonly #raycaster = new Raycaster();
  readonly #resize: ResizeObserver;
  readonly #timer = new Timer();
  #bursts: Burst[] = [];
  #built: Object3D[] = [];
  #room: Room | null = null;
  #board: Board | null = null;
  #size = { width: 12, depth: 8, height: 4 };
  #columns = 1;
  #benchX = 0;
  #bench: Bench | null = null;
  #stage: Stage | null = null;
  #papers = new Map<string, Paper>();
  /** Papers being brought to a desk, one line at each, until each has been read. */
  #handIns: HandIn[] = [];
  /** The stretchers on the floor, each with the place it goes to. */
  #crews: { readonly crew: Crew; readonly slot: number }[] = [];
  /** Decisions whose note somebody is on the way to pin up: the board shows them once it is there. */
  readonly #unwritten = new Set<string>();
  #lamps = 1;
  /** Whether something on show still waits for an errand to bring it up to date. */
  #behind = false;
  #moved = false;
  #frame = 0;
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
    this.#scene.add(this.#ambient, this.#sun, this.#sun.target);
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
    this.setTime(Date.now());
    this.#fit();
    this.#loop();
  }

  /** Whether somebody is still on the way: the next moment is better shown once they are there. */
  get busy(): boolean {
    return [...this.#players.values()].some((player) => player.errands.busy);
  }

  /** Builds the room for a shift: its plan on the wall, and a place on the bench for everyone who works it. */
  build(papers: readonly Paper[], cast: Cast, nameOf: (figure: Figure) => string): void {
    for (const part of this.#built) {
      this.#scene.remove(part);
      disposeAll(part);
    }
    this.#players.clear();
    this.#stage = null;
    this.#handIns = [];
    this.#dismiss();
    this.#unwritten.clear();
    const board = boardSize(papers.length);
    const plan = board.width;
    const seats = benchWidth(cast.figures.length);
    this.#columns = Math.min(DESKS_PER_ROW, cast.slots);
    const rows = Math.ceil(cast.slots / this.#columns);
    const width = Math.max(EDGE + plan + SHELF + seats + EDGE + 0.9, this.#columns * DESK_SPACE.x + 1);
    const depth = FIRST_ROW + (rows - 1) * DESK_SPACE.z + FRONT;
    this.#size = { width, depth, height: board.height + OVER_BOARD };
    const wall = -depth / 2 + WALL_AT;
    this.#room = new Room(this.#size, EDGE + plan + 0.2, -width / 2 + EDGE + plan + SHELF / 2);
    this.#board = new Board(papers, board, this.palette);
    at(this.#board.group, -width / 2 + EDGE + plan / 2, 0, wall + 0.16);
    this.#board.group.updateMatrixWorld(true);
    this.#bench = new Bench(cast.figures.length);
    this.#benchX = width / 2 - EDGE - 0.9 - seats / 2;
    at(this.#bench.group, this.#benchX, 0, -depth / 2 + BENCH_AT);
    this.#built = [this.#room.group, this.#board.group, this.#bench.group];
    cast.figures.forEach((figure, seat) => {
      const robot = new Robot(figure, nameOf(figure));
      const desk = new Desk(figure, this.palette);
      this.#players.set(figure.id, { figure, robot, desk, errands: new Errands(robot), seat, where: new Vector3() });
      this.#built.push(robot.group, desk.group);
    });
    this.#scene.add(...this.#built);
    for (const paper of papers) {
      const parts = this.#board.partsOf(paper.itemId);
      if (parts !== undefined) mark({ kind: "station", itemId: paper.itemId }, parts.face);
    }
    this.#light();
    this.#moved = false;
    this.#frameRoom();
  }

  /** Shows the floor at one moment: acted out from the moment before where `acted`, else as it stands. */
  show(stage: Stage, acted: boolean): void {
    const before = this.#stage;
    this.#stage = stage;
    this.#papers = new Map(stage.papers.map((paper) => [paper.itemId, paper]));
    this.#room?.dim(stage.paused ? this.palette.paused : null);
    for (const actor of stage.actors) this.#name(actor);
    if (before === null || !acted || this.reducedMotion) {
      this.#settle(stage);
      return;
    }
    const trips = tripsBetween(before, stage);
    // The desk of somebody who left goes once its paper is gone from it, whoever took it.
    const takenUp = new Set([...trips.values()].flatMap((trip) => trip.pickUp.map((each) => each.itemId)));
    for (const { itemId, left } of before.papers) {
      if (left === null || takenUp.has(itemId) || this.#papers.get(itemId)?.left !== null) continue;
      if (stage.actors.find((actor) => actor.figureId === left.figureId)?.slot === null) this.#players.get(left.figureId)?.desk.bring(false);
    }
    const carried = new Set([...trips.values()].flatMap((trip) => [...trip.hang, ...trip.take]));
    for (const paper of stage.papers) if (!carried.has(paper.itemId)) this.#hang(paper.itemId);
    const deliveries = [...trips.values()].flatMap((trip) => trip.give);
    const { lines, at: handIns } = lineUp(this.#handIns, deliveries);
    this.#handIns = [...lines];
    const notes = this.#notesBetween(before, stage);
    this.#park();
    const waited = new Set([...trips.values()].flatMap((trip) => [...trip.give.map((delivery) => delivery.to), ...trip.receive]));
    for (const actor of stage.actors) {
      const was = before.actors.find((candidate) => candidate.figureId === actor.figureId);
      const departure = stage.departures.find((each) => each.figureId === actor.figureId && !before.departures.some((known) => known.id === each.id));
      const brought = deliveries.filter((delivery) => delivery.to === actor.figureId);
      if (was !== undefined) this.#act(was, actor, { trip: trips.get(actor.figureId), waited: waited.has(actor.figureId), handIns, brought, notes: notes.get(actor.figureId), departure });
    }
    this.#behind = true;
  }

  /** Lights the workshop for the moment it shows, on the person's own clock. */
  setTime(time: number): void {
    this.#room?.setTime(time);
    const sky = skyAt(time);
    this.container.style.background = skyBackground(sky);
    this.#lamps = sky.lamps;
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
    this.#resize.disconnect();
    this.#renderer.domElement.removeEventListener("pointerdown", this.#press);
    this.#renderer.domElement.removeEventListener("pointerup", this.#release);
    this.#renderer.domElement.removeEventListener("pointermove", this.#drag);
    this.#renderer.domElement.removeEventListener("pointercancel", this.#cancel);
    this.#renderer.domElement.removeEventListener("wheel", this.#manual);
    this.#controls.dispose();
    this.#timer.dispose();
    disposeAll(this.#scene);
    this.#sun.dispose();
    this.#renderer.dispose();
    this.#renderer.domElement.remove();
  }

  #light(): void {
    this.#room?.light(this.#lamps);
    for (const { desk } of this.#players.values()) desk.light(this.#lamps);
  }

  /** Who a figure is in the shift just now: what a click on it opens, and whether it wears the cap. */
  #name(actor: Actor): void {
    const player = this.#players.get(actor.figureId);
    if (player === undefined) return;
    mark(actor.workerId === null ? null : { kind: "worker", workerId: actor.workerId }, player.robot.group, player.robot.body, player.desk.group);
    player.robot.wearCap(actor.coordinates);
    const numbers = actor.papers.slice(-1).flatMap((itemId) => this.#papers.get(itemId)?.number ?? []);
    player.robot.task(actor.slot === null || numbers[0] === undefined ? null : (this.palette.labels?.item(numbers[0]) ?? String(numbers[0])));
    player.desk.lead(actor.coordinates);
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

  /** Lays on a figure's desk what it has in hand now, but papers still being brought to it and not yet read. */
  #lay(figureId: string): void {
    const player = this.#players.get(figureId);
    const actor = this.#stage?.actors.find((candidate) => candidate.figureId === figureId);
    if (player === undefined || actor === undefined) return;
    const coming = new Set(this.#handIns.flatMap((line) => (line.to === figureId ? line.unread : [])));
    const papers = actor.papers.filter((itemId) => !coming.has(itemId)).flatMap((itemId) => this.#papers.get(itemId) ?? []);
    // A desk somebody left keeps the paper of the item it left.
    const own = papers.length > 0 || actor.slot !== null ? papers : [...this.#papers.values()].filter((paper) => paper.left?.figureId === figureId);
    player.desk.show(own, this.palette);
    const current = own.at(-1);
    mark(current === undefined ? null : { kind: "station", itemId: current.itemId }, player.desk.screen);
    mark(decisionPick(papers), player.desk.bubble, player.desk.speech);
  }

  #refresh(stage: Stage): void {
    for (const paper of stage.papers) this.#hang(paper.itemId);
    for (const actor of stage.actors) this.#lay(actor.figureId);
    this.#park();
    this.#behind = false;
  }

  /** Puts everyone where they are at this moment, with no walking. */
  #settle(stage: Stage): void {
    for (const burst of this.#bursts) {
      this.#scene.remove(burst.group);
      disposeAll(burst.group);
    }
    this.#bursts = [];
    // A jump drops every errand on the way, so nobody waits on a line or a note any more.
    for (const line of this.#handIns) line.end();
    this.#handIns = [];
    this.#dismiss();
    this.#unwritten.clear();
    for (const actor of stage.actors) {
      const player = this.#players.get(actor.figureId);
      if (player === undefined) continue;
      const spot = this.#spotOf(actor, player);
      player.robot.group.rotation.set(0, 0, 0, "XYZ");
      player.robot.group.visible = true;
      player.robot.say(null);
      player.errands.jump(spot);
      player.where = spot.at;
      const deserted = stage.papers.find((paper) => paper.left?.figureId === actor.figureId)?.left ?? null;
      const slot = actor.slot ?? deserted?.slot ?? null;
      player.desk.bring(slot !== null);
      player.desk.dim(actor.slot === null && deserted !== null);
      if (slot !== null) {
        const { x, z } = this.#deskAt(slot);
        player.desk.place(x, z, true);
      } else player.desk.live(0, 1);
    }
    this.#refresh(stage);
  }

  /** Sends every stretcher away at once. */
  #dismiss(): void {
    for (const { crew } of this.#crews) {
      this.#scene.remove(crew.group);
      disposeAll(crew.group);
    }
    this.#crews = [];
  }

  #deskAt(slot: number): Vector3 {
    const row = Math.floor(slot / this.#columns);
    return new Vector3(((slot % this.#columns) - (this.#columns - 1) / 2) * DESK_SPACE.x, 0, -this.#size.depth / 2 + FIRST_ROW + row * DESK_SPACE.z);
  }

  #seatAt(slot: number): Vector3 {
    const desk = this.#deskAt(slot);
    return new Vector3(desk.x + SEAT.x, SITS, desk.z + SEAT.z);
  }

  /** Beside a desk, where a paper changes hands. */
  #besideDesk(slot: number): Vector3 {
    const desk = this.#deskAt(slot);
    return new Vector3(desk.x + DESK_SPACE.x / 2 - 0.14, 0, desk.z + SEAT.z);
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
    if (actor.asleep) pose = POSES.sleep;
    return { at: actor.slot === null ? this.#benchAt(player.seat) : this.#seatAt(actor.slot), facing: actor.slot === null ? FACING_PERSON : SEAT_FACING, pose, holds: pose === POSES.read };
  }

  /** The walkway between the desks of a column and the next, at the x of a place in it. */
  #gapBy(x: number): number {
    const column = Math.round((x - this.#deskAt(0).x) / DESK_SPACE.x);
    return this.#deskAt(0).x + column * DESK_SPACE.x + DESK_SPACE.x / 2 - 0.2;
  }

  /** The way between two places: out to the aisle, along it, and in again, round the desks and not through them. */
  #way(from: Vector3, to: Vector3): readonly Vector3[] {
    const first = -this.#size.depth / 2 + FIRST_ROW;
    const turnsBy = (place: Vector3): readonly Vector3[] => {
      if (place.z < first) return [new Vector3(place.x, 0, this.#aisle)];
      const gap = this.#gapBy(place.x);
      return [new Vector3(gap, 0, place.z), new Vector3(gap, 0, this.#aisle)];
    };
    return [...turnsBy(from), ...[...turnsBy(to)].reverse(), new Vector3(to.x, 0, to.z)];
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

  /** Walks a figure the way round the desks to a place, pushing its desk where `withDesk`; a figure already there stays put. */
  #go(player: Player, to: Vector3, withDesk = false): void {
    if (!withDesk && player.where.distanceTo(to) < THERE) return;
    player.errands.walk(this.#way(player.where, to), withDesk ? player.desk : null);
    player.where = to;
  }

  /**
   * What a figure does about a change: stamps and hangs up the papers it closes, brings papers back in
   * line, brings its desk or takes it away, fetches papers, reads what it is brought, and pins up the
   * decisions it parked.
   */
  #act(was: Actor, now: Actor, cue: Cue): void {
    const player = this.#players.get(now.figureId);
    if (player === undefined) return;
    const { trip, waited, brought, notes, departure } = cue;
    if (departure !== undefined) {
      if (was.slot === null) this.#comeFirst(player, departure.slot);
      this.#dropOut(player, departure);
    }
    if (departure !== undefined && now.slot === null) {
      player.errands.settle(this.#spotOf(now, player));
      return;
    }
    const arrives = now.slot !== null && (was.slot === null || departure !== undefined);
    const leaves = now.slot === null && was.slot !== null;
    const moves = trip !== undefined || arrives || leaves;
    if (!moves && brought.length === 0 && notes === undefined) {
      this.#stay(player, was, now, waited);
      return;
    }
    if (trip !== undefined) this.#handBack(player, was, trip, cue.handIns);
    if (leaves) this.#rollOut(player, trip === undefined ? null : was.slot);
    this.#takeOn(player, now, arrives, trip ?? NO_TRIP);
    const line = cue.handIns.get(now.figureId);
    if (line !== undefined && brought.length > 0) {
      this.#sitDown(player, now);
      this.#readIn(player, now, line, brought);
    }
    if (notes !== undefined) this.#pinUp(player, notes);
    this.#sitDown(player, now);
  }

  /** Hangs up the papers it is done with, and brings the others it had back to whoever gave them. */
  #handBack(player: Player, was: Actor, { hang, stamp, give }: Trip, handIns: ReadonlyMap<string, HandIn>): void {
    for (const itemId of hang) this.#hangUp(player, was, itemId, stamp.includes(itemId));
    for (const delivery of give) {
      const to = handIns.get(delivery.to);
      if (to !== undefined) this.#deliver(player, delivery, to);
    }
  }

  /** Takes up what others left, comes to its place when it `arrives`, and fetches the papers it works on. */
  #takeOn(player: Player, now: Actor, arrives: boolean, { pickUp, receive, take }: Trip): void {
    const place = arrives ? now.slot : null;
    const takesOver = place !== null && pickUp[0]?.slot === place;
    for (const desertion of pickUp) this.#takeUp(player, desertion, takesOver);
    if (takesOver) this.#inherit(player, place);
    else if (place !== null) this.#rollIn(player, place, now.coordinates && receive.some((id) => id !== now.figureId && this.#players.has(id)));
    for (const figureId of receive) this.#collect(player, figureId);
    for (const itemId of take) this.#takeDown(player, itemId);
  }

  /** It has nothing to fetch or bring: its desk shows what it holds, and it takes the pose of the moment. */
  #stay(player: Player, was: Actor, now: Actor, waited: boolean): void {
    if (!waited) this.#lay(now.figureId);
    if (was.asleep !== now.asleep || was.reads !== now.reads || player.errands.busy) player.errands.settle(this.#spotOf(now, player));
  }

  #sitDown(player: Player, now: Actor): void {
    const { robot, errands } = player;
    const spot = this.#spotOf(now, player);
    const walks = player.where.distanceTo(spot.at) >= THERE;
    this.#go(player, spot.at);
    errands.act(walks ? POSES.stand : spot.pose, walks ? 0.05 : 0, () => {
      robot.carry(false);
      this.#lay(now.figureId);
    });
    errands.settle(spot);
  }

  /** Hangs a paper back on the board, stamped first at the desk when it closes the item itself. */
  #hangUp(player: Player, was: Actor, itemId: string, stamps: boolean): void {
    const { robot, errands } = player;
    const seated = was.slot !== null && player.where.distanceTo(this.#seatAt(was.slot)) < THERE;
    if (seated && stamps) errands.act(POSES.stamp, BEATS.stamp, () => undefined, SEAT_FACING);
    errands.act(POSES.stand, 0.1, () => { robot.carry(true); });
    this.#go(player, this.#atBoard(itemId));
    errands.act(POSES.reach, 0.55, () => { this.#close(itemId, robot); }, FACING_WALL);
  }

  /** Rolls its desk away through the door, from the place it fetched it at. */
  #rollOut(player: Player, from: number | null): void {
    const { desk, errands } = player;
    if (from !== null) this.#go(player, this.#seatAt(from));
    errands.act(POSES.stand, 0.1, () => { desk.show([], this.palette); });
    this.#go(player, this.#door, true);
    errands.act(POSES.stand, 0.1, () => { desk.bring(false); });
  }

  /** Sits down where the one before it sat: the desk is its own from here on. */
  #inherit(player: Player, slot: number): void {
    const { desk, errands } = player;
    const place = this.#deskAt(slot);
    errands.act(POSES.stand, 0.05, () => {
      desk.show([], this.palette);
      desk.dim(false);
      desk.place(place.x, place.z, true);
      desk.bring(true);
    });
  }

  /** Rolls its desk in to its place, once whoever had it has rolled its own away where `waits`. */
  #rollIn(player: Player, slot: number, waits: boolean): void {
    const { desk, errands } = player;
    this.#go(player, this.#door);
    if (waits) errands.act(POSES.stand, 1.2, () => undefined);
    errands.act(POSES.stand, 0.1, () => {
      desk.push(this.#door.x - 1, this.#door.z, -Math.PI / 2);
      desk.show([], this.palette);
      desk.bring(true);
    });
    const place = this.#deskAt(slot);
    this.#go(player, this.#seatAt(slot), true);
    errands.act(POSES.stand, 0.15, () => { desk.place(place.x, place.z); });
  }

  /** Gets a paper from another figure, beside its desk. */
  #collect(player: Player, figureId: string): void {
    const { robot, errands } = player;
    const slot = this.#slotOf(figureId);
    const visitor = this.#besideDesk(slot);
    const facing = facingTo(visitor, this.#seatAt(slot));
    this.#go(player, visitor);
    errands.act(POSES.stand, BEATS.hand, () => {
      robot.carry(true);
      this.#lay(figureId);
    }, facing);
    errands.act(POSES.queue, BEATS.hand, () => undefined, facing);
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

  /** It joined and left within one change: it still comes to its desk and gets its paper before it leaves. */
  #comeFirst(player: Player, slot: number): void {
    this.#rollIn(player, slot, false);
    player.errands.act(POSES.type, 0.6, () => { this.#lay(player.figure.id); }, SEAT_FACING);
  }

  /**
   * Somebody leaves its item before it is done. Taken off by the person, it gets up and walks to the
   * bench. Otherwise it is unwell: it shows why, goes limp, and is carried off on a stretcher, and comes
   * back to the bench once it has rested. Its paper stays on its desk either way.
   */
  #dropOut(player: Player, { reason, slot }: Departure): void {
    const { robot, desk, errands } = player;
    const word = this.palette.labels?.left[reason] ?? null;
    const bench = this.#benchAt(player.seat);
    if (this.#stage?.papers.some((paper) => paper.left?.figureId === player.figure.id) === true) this.#lay(player.figure.id);
    errands.act(POSES.wait, 0.1, () => { robot.say(word); }, SEAT_FACING);
    if (reason === LEAVE_REASONS.takenOff) {
      errands.act(POSES.stand, 0.5, () => { desk.dim(true); });
      this.#go(player, bench);
      errands.act(POSES.stand, 0.2, () => { robot.say(null); });
      return;
    }
    for (const { pose, seconds } of LEAVING[reason]) errands.act(pose, seconds, () => undefined, SEAT_FACING);
    const beside = this.#besideDesk(slot);
    const crew = new Crew(robot, [this.#door, ...this.#way(this.#door, beside)], this.#crews.filter((each) => !each.crew.gone).length * NEXT_CREW);
    this.#crews.push({ crew, slot });
    this.#scene.add(crew.group);
    errands.act(POSES.slump, 0.1, () => {
      desk.dim(true);
      crew.call();
    }, SEAT_FACING);
    errands.wait({ pose: POSES.slump, facing: SEAT_FACING, until: () => crew.here, longest: CARE_PATIENCE.comes });
    errands.wait({ pose: POSES.lie, until: () => crew.gone, longest: CARE_PATIENCE.leaves });
    errands.act(POSES.lie, REST, () => {
      robot.group.rotation.set(0, 0, 0, "XYZ");
      robot.group.position.copy(this.#door);
      robot.group.visible = true;
    });
    player.where = this.#door;
    this.#go(player, bench);
    errands.act(POSES.stand, 0.2, () => { robot.say(null); });
  }

  /** Takes up the paper of somebody who left, from its desk, once the stretcher has cleared the place. */
  #takeUp(player: Player, { itemId, from, slot }: Trip["pickUp"][number], sits: boolean): void {
    const { robot, errands } = player;
    const beside = this.#besideDesk(slot);
    const facing = facingTo(beside, this.#seatAt(slot));
    this.#go(player, new Vector3(this.#gapBy(beside.x), 0, this.#aisle));
    errands.wait({ pose: POSES.stand, until: () => this.#crews.every((each) => each.slot !== slot || each.crew.gone), longest: CARE_PATIENCE.comes + CARE_PATIENCE.leaves });
    this.#go(player, beside);
    errands.act(POSES.reach, BEATS.hand, () => {
      robot.carry(true);
      this.#hang(itemId);
      const before = this.#players.get(from);
      if (before === undefined || before === player) return;
      before.desk.show([], this.palette);
      before.desk.dim(false);
      // Its desk goes with whoever sat there, unless somebody sits down at it now.
      if (sits) before.desk.vanish();
      else before.desk.bring(false);
    }, facing);
    errands.act(POSES.queue, BEATS.hand, () => undefined, facing);
  }

  /**
   * Brings a paper back to the desk that takes it over. The first in line goes straight there; anyone
   * after it waits in its own place, steps up once the one before has been read and has walked off,
   * hands the paper over, and stays until it has been read too.
   */
  #deliver(player: Player, delivery: Delivery, line: HandIn): void {
    const { robot, errands } = player;
    const slot = this.#slotOf(delivery.to);
    const head = this.#besideDesk(slot);
    const reader = this.#seatAt(slot);
    const place = Math.max(0, line.placeOf(delivery));
    errands.act(POSES.stand, 0.1, () => { robot.carry(true); });
    const path = this.#gapBy(head.x);
    const waiting = place === 0 ? undefined : lineOf({ head, path, side: path + LINE_SIDE, aisle: this.#aisle }, line.deliveries.length - 1)[place - 1];
    if (waiting === undefined) this.#go(player, head);
    else {
      errands.walk([...this.#way(player.where, waiting.approach), waiting.at]);
      errands.wait({ pose: POSES.queue, facing: facingTo(waiting.at, reader), until: () => line.isTurn(delivery), longest: BEATS.patience * place });
      errands.act(POSES.queue, BEATS.clear, () => undefined);
      errands.walk(waiting.onward);
      player.where = head;
    }
    const toReader = facingTo(head, reader);
    errands.act(POSES.queue, BEATS.hand, () => {
      robot.carry(false);
      line.hand(delivery);
    }, toReader);
    errands.wait({ pose: POSES.stand, facing: toReader, until: () => line.isRead(delivery), longest: BEATS.patience * (place + 1) });
  }

  /** Reads each paper brought to it as it comes, and types at its own work, or waits, in between. */
  #readIn(player: Player, now: Actor, line: HandIn, deliveries: readonly Delivery[]): void {
    const { robot, errands } = player;
    const slot = this.#slotOf(now.figureId);
    const visitor = this.#besideDesk(slot);
    const facing = facingTo(this.#seatAt(slot), visitor);
    const brought = new Set(deliveries.map((delivery) => delivery.itemId));
    const meanwhile = now.papers.some((itemId) => !brought.has(itemId)) ? POSES.type : POSES.wait;
    deliveries.forEach((delivery) => {
      const place = line.placeOf(delivery);
      const helper = this.#players.get(delivery.from);
      errands.wait({
        pose: meanwhile, facing: SEAT_FACING,
        until: () => line.isHanded(delivery) || (helper !== undefined && helper.robot.group.position.distanceTo(visitor) < THERE),
        longest: BEATS.patience * (place + 1),
      });
      errands.wait({ pose: POSES.wait, facing, until: () => line.isHanded(delivery), longest: BEATS.hand + BEATS.clear });
      errands.act(POSES.read, BEATS.read, () => {
        robot.carry(false);
        line.read(delivery);
        this.#lay(now.figureId);
      }, facing - 0.34);
      errands.act(POSES.wait, 0.32, () => undefined, SEAT_FACING);
    });
  }

  /** Walks to the decisions board and pins each decision's note up, one after another. */
  #pinUp(player: Player, { decisionIds, at }: Notes): void {
    this.#go(player, at);
    for (const decisionId of decisionIds) {
      player.errands.act(POSES.write, BEATS.write * 0.38, () => { this.#pin(decisionId); }, FACING_WALL);
      player.errands.act(POSES.write, BEATS.write * 0.62, () => undefined, FACING_WALL);
    }
  }

  /** The place a figure's desk stands in; the coordinator's when it has none. */
  #slotOf(figureId: string): number {
    return this.#stage?.actors.find((actor) => actor.figureId === figureId)?.slot ?? 0;
  }

  /** Hangs a paper back up, and cheers when it is done. */
  #close(itemId: string, robot: Robot): void {
    robot.carry(false);
    this.#hang(itemId);
    if (this.#papers.get(itemId)?.state !== STATION_STATES.done) return;
    const burst = new Burst(this.#board?.placeOf(itemId) ?? new Vector3());
    this.#bursts.push(burst);
    this.#scene.add(burst.group);
  }

  #fit(): void {
    const width = Math.max(1, this.container.clientWidth);
    const height = Math.max(1, this.container.clientHeight);
    this.#renderer.setSize(width, height);
    this.#camera.aspect = width / height;
    this.#camera.updateProjectionMatrix();
    if (!this.#moved) this.#frameRoom();
  }

  /** Points the camera at the middle of the room, from as near as still shows all of it. */
  #frameRoom(): void {
    const { width, depth, height } = this.#size;
    const half = Math.tan((FIELD_OF_VIEW * Math.PI) / 360);
    const across = (width + 0.4) / 2 / (half * this.#camera.aspect) + depth * 0.12;
    const along = (depth * 0.5 + height + 1.2) / 2 / half + depth * 0.2;
    const distance = Math.max(across, along);
    this.#controls.target.set(0, height * 0.3, 0);
    this.#camera.position.copy(this.#controls.target).addScaledVector(VIEW, distance);
    this.#controls.maxDistance = distance * 1.8;
    this.#controls.update();
    this.#director.frame();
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

  readonly #loop = (): void => {
    this.#frame = requestAnimationFrame(this.#loop);
    this.#timer.update();
    if (!this.reducedMotion) {
      const passed = Math.min(this.#timer.getDelta(), LONGEST_FRAME);
      const time = this.#timer.getElapsed();
      for (const { robot, desk, errands } of this.#players.values()) {
        errands.live(passed, this.pace);
        robot.live(time, passed);
        if (robot.seated) desk.face(robot.group.rotation.y);
        desk.live(time, passed * this.pace);
      }
      for (const { crew } of this.#crews) crew.live(time, passed, this.pace);
      this.#crews = this.#crews.filter(({ crew }) => {
        if (!crew.gone) return true;
        this.#scene.remove(crew.group);
        disposeAll(crew.group);
        return false;
      });
      if (this.#following && this.#pressedAt === null) this.#director.follow(this.#players.values(), passed, this.#camera.aspect);
      this.#bursts = this.#bursts.filter((burst) => {
        if (burst.live(passed)) return true;
        this.#scene.remove(burst.group);
        disposeAll(burst.group);
        return false;
      });
      if (this.#behind && !this.busy && this.#stage !== null) this.#refresh(this.#stage);
    }
    this.#controls.update();
    this.#renderer.render(this.#scene, this.#camera);
  };
}
