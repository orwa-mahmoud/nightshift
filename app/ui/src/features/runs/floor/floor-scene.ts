import { AmbientLight, DirectionalLight, type Material, Mesh, MeshBasicMaterial, MeshStandardMaterial, type Object3D, PCFShadowMap, PerspectiveCamera, Raycaster, Scene, Sprite, Timer, Vector2, Vector3, WebGLRenderer } from "three";
import { OrbitControls } from "three/examples/jsm/controls/OrbitControls.js";
import type { Cast, Figure } from "./cast";
import { STATION_STATES } from "./replay";
import { Bench, benchWidth, SEAT_HEIGHT } from "./scene/bench";
import { Board } from "./scene/board";
import { Burst } from "./scene/burst";
import { Desk, SEAT, SEAT_FACING } from "./scene/desk";
import { Errands, type Spot } from "./scene/errands";
import type { FloorPalette } from "./scene/palette";
import { POSES, Robot } from "./scene/robot";
import { Room, WALL_AT } from "./scene/room";
import { at } from "./scene/shapes";
import { skyAt, skyBackground } from "./scene/sky";
import type { Actor, Paper, Stage } from "./stage";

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
  /** Figures to hand a paper to. */
  readonly give: string[];
  /** Figures to get a paper from. */
  readonly receive: string[];
}

/** Every change of hands between two moments, as what each figure has to do about it. */
const tripsBetween = (before: Stage, now: Stage): ReadonlyMap<string, Trip> => {
  const trips = new Map<string, Trip>();
  const tripOf = (figureId: string): Trip => {
    const trip = trips.get(figureId) ?? { hang: [], take: [], give: [], receive: [] };
    trips.set(figureId, trip);
    return trip;
  };
  const coordinator = now.actors.find((actor) => actor.coordinates)?.figureId;
  const previous = new Map(before.papers.map((paper) => [paper.itemId, paper]));
  for (const paper of now.papers) {
    const was = previous.get(paper.itemId);
    if (was === undefined) continue;
    const closes = isClosed(paper) && !isClosed(was);
    if (paper.holders.length === 0) {
      const by = was.holders.at(-1) ?? (closes ? coordinator : undefined);
      if (by !== undefined) tripOf(by).hang.push(paper.itemId);
      continue;
    }
    const newcomers = paper.holders.filter((id) => !was.holders.includes(id));
    for (const figureId of newcomers) {
      const from = was.holders.find((id) => !paper.holders.includes(id)) ?? was.holders[0];
      const helped = from !== undefined && before.actors.some((actor) => actor.figureId === from && !actor.coordinates);
      if (from === undefined) tripOf(figureId).take.push(paper.itemId);
      // A helper brings the paper back to the coordinator; everyone else goes to get theirs.
      else if (helped && figureId === coordinator) tripOf(from).give.push(figureId);
      else tripOf(figureId).receive.push(from);
    }
  }
  return trips;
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
    this.#controls.enableDamping = !reducedMotion;
    this.#controls.maxPolarAngle = Math.PI / 2.1;
    this.#controls.minDistance = 5;
    // Once the person has moved the camera, a change of the window's size leaves it where they put it.
    this.#controls.addEventListener("start", () => { this.#moved = true; });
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
    const carried = new Set([...trips.values()].flatMap((trip) => [...trip.hang, ...trip.take]));
    for (const paper of stage.papers) if (!carried.has(paper.itemId)) this.#hang(paper.itemId);
    const waited = new Set([...trips.values()].flatMap((trip) => [...trip.give, ...trip.receive]));
    for (const actor of stage.actors) {
      const was = before.actors.find((candidate) => candidate.figureId === actor.figureId);
      if (was !== undefined) this.#act(was, actor, trips.get(actor.figureId), waited.has(actor.figureId));
    }
    this.#behind = true;
  }

  /** Lights the workshop for the moment it shows, on the person's own clock. */
  setTime(time: number): void {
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

  /** Lays on a figure's desk what it has in hand now. */
  #lay(figureId: string): void {
    const player = this.#players.get(figureId);
    const actor = this.#stage?.actors.find((candidate) => candidate.figureId === figureId);
    if (player === undefined || actor === undefined) return;
    const papers = actor.papers.flatMap((itemId) => this.#papers.get(itemId) ?? []);
    player.desk.show(papers, this.palette);
    const current = papers.at(-1);
    mark(current === undefined ? null : { kind: "station", itemId: current.itemId }, player.desk.screen);
    mark(decisionPick(papers), player.desk.bubble, player.desk.speech);
  }

  #refresh(stage: Stage): void {
    for (const paper of stage.papers) this.#hang(paper.itemId);
    for (const actor of stage.actors) this.#lay(actor.figureId);
    this.#behind = false;
  }

  /** Puts everyone where they are at this moment, with no walking. */
  #settle(stage: Stage): void {
    for (const burst of this.#bursts) {
      this.#scene.remove(burst.group);
      disposeAll(burst.group);
    }
    this.#bursts = [];
    for (const actor of stage.actors) {
      const player = this.#players.get(actor.figureId);
      if (player === undefined) continue;
      const spot = this.#spotOf(actor, player);
      player.robot.carry(false);
      player.errands.jump(spot);
      player.where = spot.at;
      player.desk.bring(actor.slot !== null);
      if (actor.slot !== null) {
        const { x, z } = this.#deskAt(actor.slot);
        player.desk.place(x, z, true);
      } else player.desk.live(0, 1);
    }
    this.#refresh(stage);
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
    return new Vector3(desk.x + DESK_SPACE.x / 2 - 0.35, 0, desk.z + SEAT.z);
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

  #spotOf(actor: Actor, player: Player): Spot {
    const pose = actor.asleep ? POSES.sleep : POSES.type;
    return { at: actor.slot === null ? this.#benchAt(player.seat) : this.#seatAt(actor.slot), facing: actor.slot === null ? FACING_PERSON : SEAT_FACING, pose };
  }

  /** The way between two places: out to the aisle, along it, and in again, round the desks and not through them. */
  #way(from: Vector3, to: Vector3): readonly Vector3[] {
    const first = -this.#size.depth / 2 + FIRST_ROW;
    const gapBy = (x: number): number => {
      const column = Math.round((x - this.#deskAt(0).x) / DESK_SPACE.x);
      return this.#deskAt(0).x + column * DESK_SPACE.x + DESK_SPACE.x / 2 - 0.2;
    };
    const turnsBy = (place: Vector3): readonly Vector3[] => {
      if (place.z < first) return [new Vector3(place.x, 0, this.#aisle)];
      const gap = gapBy(place.x);
      return [new Vector3(gap, 0, place.z), new Vector3(gap, 0, this.#aisle)];
    };
    return [...turnsBy(from), ...[...turnsBy(to)].reverse(), new Vector3(to.x, 0, to.z)];
  }

  /** What a figure does about a change: hangs up and fetches papers, hands them over, brings its desk or takes it away. */
  #act(was: Actor, now: Actor, trip: Trip | undefined, waited: boolean): void {
    const player = this.#players.get(now.figureId);
    if (player === undefined) return;
    const { robot, desk, errands } = player;
    const arrives = now.slot !== null && was.slot === null;
    const leaves = now.slot === null && was.slot !== null;
    const spot = this.#spotOf(now, player);
    if (trip === undefined && !arrives && !leaves) {
      if (!waited) this.#lay(now.figureId);
      if (was.asleep !== now.asleep || errands.busy) errands.settle(spot);
      return;
    }
    const go = (to: Vector3, withDesk = false): void => {
      errands.walk(this.#way(player.where, to), withDesk ? desk : null);
      player.where = to;
    };
    const stand = (seconds: number, done: () => void): void => { errands.act(POSES.stand, seconds, done); };

    for (const itemId of trip?.hang ?? []) {
      stand(0.1, () => { robot.carry(true); });
      go(this.#atBoard(itemId));
      errands.act(POSES.reach, 0.55, () => { this.#close(itemId, robot); }, FACING_WALL);
    }
    for (const figureId of trip?.give ?? []) {
      stand(0.1, () => { robot.carry(true); });
      go(this.#besideDesk(this.#slotOf(figureId)));
      stand(0.3, () => {
        robot.carry(false);
        this.#lay(figureId);
      });
    }
    if (leaves) {
      if (trip !== undefined) go(this.#seatAt(was.slot));
      stand(0.1, () => { desk.show([], this.palette); });
      go(this.#door, true);
      stand(0.1, () => { desk.bring(false); });
    }
    if (arrives) {
      go(this.#door);
      // Whoever had this place rolls its own desk away first.
      if (now.coordinates && [...this.#players.keys()].some((id) => id !== now.figureId && trip?.receive.includes(id))) stand(1.2, () => undefined);
      stand(0.1, () => {
        desk.push(this.#door.x - 1, this.#door.z, -Math.PI / 2);
        desk.show([], this.palette);
        desk.bring(true);
      });
      const place = this.#deskAt(now.slot);
      go(this.#seatAt(now.slot), true);
      stand(0.15, () => { desk.place(place.x, place.z); });
    }
    for (const figureId of trip?.receive ?? []) {
      go(this.#besideDesk(this.#slotOf(figureId)));
      stand(0.3, () => {
        robot.carry(true);
        this.#lay(figureId);
      });
    }
    for (const itemId of trip?.take ?? []) {
      go(this.#atBoard(itemId));
      errands.act(POSES.reach, 0.5, () => {
        robot.carry(true);
        this.#hang(itemId);
      }, FACING_WALL);
    }
    go(spot.at);
    stand(0.05, () => {
      robot.carry(false);
      this.#lay(now.figureId);
    });
    errands.settle(spot);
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
    const reach = Math.hypot(width, depth) / 2 + 2;
    this.#sun.position.set(-reach * 0.5, reach * 1.2, reach * 0.8);
    Object.assign(this.#sun.shadow.camera, { left: -reach, right: reach, top: reach, bottom: -reach, near: 0.5, far: reach * 4 });
    this.#sun.shadow.camera.updateProjectionMatrix();
  }

  readonly #press = (event: PointerEvent): void => {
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
        desk.live(time, passed * this.pace);
      }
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
