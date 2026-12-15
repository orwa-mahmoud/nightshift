import {
  AmbientLight,
  BufferGeometry,
  DirectionalLight,
  Group,
  Line,
  LineBasicMaterial,
  type Material,
  Mesh,
  MeshBasicMaterial,
  MeshStandardMaterial,
  type Object3D,
  PCFShadowMap,
  PerspectiveCamera,
  QuadraticBezierCurve3,
  Raycaster,
  Scene,
  Sprite,
  Timer,
  Vector2,
  Vector3,
  WebGLRenderer,
} from "three";
import { OrbitControls } from "three/examples/jsm/controls/OrbitControls.js";
import type { FloorState, FloorWorker } from "./replay";
import { COORDINATOR, WORKER_STATES } from "./replay";
import { Burst } from "./scene/burst";
import type { FloorPalette } from "./scene/palette";
import { Robot } from "./scene/robot";
import { Room } from "./scene/room";
import { skyAt, skyBackground } from "./scene/sky";
import { Station, TILE } from "./scene/station";

export type { FloorPalette } from "./scene/palette";

/** What a click on the floor landed on. */
export type FloorPick = { readonly kind: "station"; readonly itemId: string } | { readonly kind: "worker"; readonly workerId: string } | { readonly kind: "decision"; readonly decisionId: string };

/** A short shift stands in one row; a long one in rows wide enough to fill the window. */
const SHORTEST_ROW = 5;
const ROW_SHAPE = 1.8;
const perRow = (stations: number): number => Math.max(SHORTEST_ROW, Math.ceil(Math.sqrt(stations * ROW_SHAPE)));
/** How far apart two stations stand, side by side and row to row: a tile and room to walk. */
const ACROSS = TILE + 1.3;
const ALONG = TILE + 1.4;
/** The room behind the first row, where the shelves stand and idle agents wait. */
const BACK = 2.6;
const LEAST_WIDTH = 10.5;
const FIELD_OF_VIEW = 34;
/** Where the camera looks from, as a direction from the middle of the room. */
const VIEW = new Vector3(0.2, 0.66, 1).normalize();
/** A worker stands beside its desk, turned to it and a little to the person. */
const BESIDE = 1.3;
const TURNED = Math.PI / 2 - 0.4;
const APART = 0.72;
const LINK_HEIGHT = 0.3;
const LINK_ARCH = 1.4;
const LINK_POINTS = 24;
const SHADOW_SIZE = 2048;
/** The longest step one frame takes, so a window that slept does not jump. */
const LONGEST_FRAME = 0.1;
/** A press that moves less than this many pixels is a click; more is a drag of the camera. */
const CLICK_SLOP_PX = 5;

/** Narrows to a line with its declared geometry and material types, as `isMesh` does for a mesh. */
const isLine = (node: Object3D): node is Line => node instanceof Line;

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
    if (isMesh(node) || isLine(node)) {
      node.geometry.dispose();
      letGo(node.material);
    }
    if (node instanceof Sprite) {
      node.material.map?.dispose();
      node.material.dispose();
    }
  });
};

const marked = (node: Object3D, pick: FloorPick | null): void => { node.userData = pick === null ? {} : { pick }; };

/** What a part stands for: its own mark, or that of the nearest thing it belongs to. */
const pickOf = (node: Object3D | null): FloorPick | undefined => {
  if (node === null) return undefined;
  return (node.userData as { pick?: FloorPick }).pick ?? pickOf(node.parent);
};

/** Whether a part is shown: hidden with anything it belongs to. */
const isShown = (node: Object3D | null): boolean => node === null || (node.visible && isShown(node.parent));

/**
 * The shift floor in 3D, as a night workshop: one desk per item, the coordinator and helpers walking
 * between them, and a bubble over every parked decision, lit by the hour it shows. It draws what
 * `FloorState` says and reports clicks; it decides nothing.
 */
export class FloorScene {
  readonly #renderer: WebGLRenderer;
  readonly #scene = new Scene();
  readonly #camera = new PerspectiveCamera(FIELD_OF_VIEW, 1, 0.1, 300);
  readonly #controls: OrbitControls;
  readonly #ambient = new AmbientLight(0xffffff, 1);
  readonly #sun = new DirectionalLight(0xffffff, 1);
  readonly #stations = new Map<string, Station>();
  readonly #workers = new Map<string, Robot>();
  readonly #raycaster = new Raycaster();
  readonly #resize: ResizeObserver;
  readonly #links = new Group();
  readonly #timer = new Timer();
  #bursts: Burst[] = [];
  #room: Room;
  #size = { width: LEAST_WIDTH, depth: BACK + ALONG };
  #lamps = 1;
  #moved = false;
  #frame = 0;
  #pressedAt: Vector2 | null = null;
  #state: FloorState | null = null;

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
    this.#scene.add(this.#ambient, this.#sun, this.#sun.target, this.#links);
    this.#room = new Room(this.#size.width, this.#size.depth);
    this.#scene.add(this.#room.group);
    this.#controls = new OrbitControls(this.#camera, this.#renderer.domElement);
    this.#controls.enableDamping = !reducedMotion;
    this.#controls.maxPolarAngle = Math.PI / 2.25;
    this.#controls.minDistance = 6;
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

  /** Lays the desks out once, in rows, and builds the room around them. */
  setStations(stations: FloorState["stations"]): void {
    for (const station of this.#stations.values()) {
      this.#scene.remove(station.group);
      disposeAll(station.group);
    }
    this.#stations.clear();
    const row = perRow(stations.length);
    const columns = Math.min(Math.max(stations.length, 1), row);
    const rows = Math.max(1, Math.ceil(stations.length / row));
    this.#size = { width: Math.max(LEAST_WIDTH, columns * ACROSS), depth: BACK + rows * ALONG };
    this.#scene.remove(this.#room.group);
    disposeAll(this.#room.group);
    this.#room = new Room(this.#size.width, this.#size.depth);
    this.#scene.add(this.#room.group);
    stations.forEach((station, index) => {
      const line = Math.floor(index / row);
      const inRow = Math.min(columns, stations.length - line * row);
      const desk = new Station(station.itemId, station.number, index, this.palette);
      desk.group.position.set(((index % row) - (inRow - 1) / 2) * ACROSS, 0, -this.#size.depth / 2 + BACK + (line + 0.5) * ALONG);
      const pick: FloorPick = { kind: "station", itemId: station.itemId };
      for (const part of [desk.group, desk.tile, desk.ring]) marked(part, pick);
      this.#scene.add(desk.group);
      this.#stations.set(station.itemId, desk);
    });
    this.#light();
    this.#moved = false;
    this.#frameRoom();
  }

  /** Shows the floor as it stood at one moment, at once: nothing here waits for an animation. */
  show(state: FloorState): void {
    const first = this.#state === null;
    this.#state = state;
    this.#paintStations(state, !first);
    this.#drawLinks(state);
    this.#dropAbsentWorkers(state);
    const helpersAt = new Map<string, number>();
    for (const worker of state.workers) this.#placeWorker(worker, helpersAt);
    this.#room.dim(state.paused ? this.palette.paused : null);
    for (const station of this.#stations.values()) station.light(this.#lamps);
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

  #light(): void {
    this.#room.light(this.#lamps);
    for (const station of this.#stations.values()) station.light(this.#lamps);
  }

  #paintStations(state: FloorState, celebrates: boolean): void {
    for (const station of state.stations) {
      const desk = this.#stations.get(station.itemId);
      if (desk === undefined) continue;
      const finished = desk.show(station, this.palette);
      const [decisionId] = station.decisionIds;
      const pick: FloorPick | null = decisionId === undefined ? null : { kind: "decision", decisionId };
      for (const part of [desk.bubble, desk.speech]) marked(part, pick);
      if (finished && celebrates && !this.reducedMotion) {
        const burst = new Burst(desk.group.position);
        this.#bursts.push(burst);
        this.#scene.add(burst.group);
      }
    }
  }

  /** An arch from each station that waits to every item it waits on, for as long as it waits. */
  #drawLinks(state: FloorState): void {
    for (const line of this.#links.children) disposeAll(line);
    this.#links.clear();
    for (const station of state.stations) {
      const to = this.#stations.get(station.itemId)?.group.position;
      for (const itemId of station.waitingOn) {
        const from = this.#stations.get(itemId)?.group.position;
        if (to === undefined || from === undefined) continue;
        const start = new Vector3(from.x, LINK_HEIGHT, from.z + TILE / 2);
        const end = new Vector3(to.x, LINK_HEIGHT, to.z + TILE / 2);
        const middle = start.clone().add(end).multiplyScalar(0.5).setY(LINK_HEIGHT + LINK_ARCH);
        this.#links.add(new Line(new BufferGeometry().setFromPoints(new QuadraticBezierCurve3(start, middle, end).getPoints(LINK_POINTS)), new LineBasicMaterial({ color: this.palette.link })));
      }
    }
  }

  #dropAbsentWorkers(state: FloorState): void {
    const present = new Set(state.workers.map((worker) => worker.id));
    for (const [id, robot] of this.#workers) {
      if (present.has(id)) continue;
      this.#scene.remove(robot.group);
      disposeAll(robot.group);
      this.#workers.delete(id);
    }
  }

  /** Sends a worker to its desk, the coordinator on one side and helpers one by one on the other, or to rest when it has none. */
  #send(robot: Robot, worker: FloorWorker, desk: Station | undefined, helpersAt: Map<string, number>): void {
    const count = helpersAt.get(worker.itemId ?? "") ?? 0;
    if (worker.role !== COORDINATOR) helpersAt.set(worker.itemId ?? "", count + 1);
    if (desk === undefined) {
      const place = worker.role === COORDINATOR ? 0 : count + 1;
      robot.target.set(this.#room.rest.x + place * APART, 0, this.#room.rest.z);
      robot.facing = 0.3;
      return;
    }
    const side = worker.role === COORDINATOR ? -1 : 1;
    const { x, z } = desk.group.position;
    robot.target.set(x + side * BESIDE, 0.18, z + 0.35 + (worker.role === COORDINATOR ? 0 : count * APART));
    robot.facing = -side * TURNED;
  }

  #placeWorker(worker: FloorWorker, helpersAt: Map<string, number>): void {
    const desk = worker.itemId === null ? undefined : this.#stations.get(worker.itemId);
    let robot = this.#workers.get(worker.id);
    const arrives = robot === undefined;
    if (robot === undefined) {
      robot = new Robot(worker.role, this.palette);
      const pick: FloorPick = { kind: "worker", workerId: worker.id };
      for (const part of [robot.group, robot.body]) marked(part, pick);
      this.#scene.add(robot.group);
      this.#workers.set(worker.id, robot);
    }
    this.#send(robot, worker, desk, helpersAt);
    robot.show(worker, this.palette);
    if (arrives || this.reducedMotion) robot.settle();
    robot.group.visible = worker.state !== WORKER_STATES.away || desk !== undefined;
  }

  /** Follows a change of theme. */
  repaint(palette: FloorPalette): void {
    this.palette = palette;
    if (this.#state !== null) this.show(this.#state);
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
    const { width, depth } = this.#size;
    const half = Math.tan((FIELD_OF_VIEW * Math.PI) / 360);
    const across = (width + 3.4) / 2 / (half * this.#camera.aspect);
    const along = (depth * 0.72 + 4.6) / 2 / half;
    const distance = Math.max(across + depth / 4, along);
    this.#controls.target.set(0, 0.6, 0);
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
      for (const robot of this.#workers.values()) robot.live(time, passed);
      for (const station of this.#stations.values()) station.live(time);
      this.#bursts = this.#bursts.filter((burst) => {
        if (burst.live(passed)) return true;
        this.#scene.remove(burst.group);
        disposeAll(burst.group);
        return false;
      });
    }
    this.#controls.update();
    this.#renderer.render(this.#scene, this.#camera);
  };
}
