import {
  AmbientLight,
  BufferGeometry,
  CanvasTexture,
  Color,
  ConeGeometry,
  DirectionalLight,
  Group,
  Mesh,
  MeshStandardMaterial,
  type Object3D,
  PerspectiveCamera,
  PlaneGeometry,
  Raycaster,
  Scene,
  SphereGeometry,
  Sprite,
  SpriteMaterial,
  Vector2,
  Vector3,
  WebGLRenderer,
  BoxGeometry,
  GridHelper,
  Line,
  LineBasicMaterial,
  MeshBasicMaterial,
  TorusGeometry,
} from "three";
import { OrbitControls } from "three/examples/jsm/controls/OrbitControls.js";
import type { FloorState, FloorWorker, StationState, WorkerRole } from "./replay";
import { COORDINATOR, WORKER_STATES } from "./replay";

/** What a click on the floor landed on. */
export type FloorPick = { readonly kind: "station"; readonly itemId: string } | { readonly kind: "worker"; readonly workerId: string } | { readonly kind: "decision"; readonly decisionId: string };

/** The scene's colours, taken from the app's theme so the floor follows light and dark. */
export interface FloorPalette {
  readonly ground: string;
  readonly station: Readonly<Record<StationState, string>>;
  readonly worker: Readonly<Record<WorkerRole, string>>;
  readonly paused: string;
  readonly decision: string;
  /** The ring around a station whose work failed. */
  readonly failed: string;
  /** The line from a station to one it waits on. */
  readonly link: string;
  readonly label: string;
  readonly grid: string;
}

const STATIONS_PER_ROW = 6;
const SPACING = 3;
const WORKER_HEIGHT = 0.9;
const DOOR = new Vector3(0, WORKER_HEIGHT, 0);
/** How far a worker moves toward its target each frame, as a share of the distance. */
const EASING = 0.12;
const BEACON_SPEED = 0.004;
const LINK_HEIGHT = 0.55;
/** A press that moves less than this many pixels is a click; more is a drag of the camera. */
const CLICK_SLOP_PX = 5;

const label = (text: string, color: string): Sprite => {
  const canvas = document.createElement("canvas");
  canvas.width = 128;
  canvas.height = 128;
  const context = canvas.getContext("2d");
  if (context !== null) {
    context.fillStyle = color;
    context.font = "600 72px 'IBM Plex Sans', system-ui, sans-serif";
    context.textAlign = "center";
    context.textBaseline = "middle";
    context.fillText(text, 64, 64);
  }
  const sprite = new Sprite(new SpriteMaterial({ map: new CanvasTexture(canvas), transparent: true, depthWrite: false }));
  sprite.scale.set(0.9, 0.9, 1);
  return sprite;
};

interface StationParts {
  readonly group: Group;
  readonly body: Mesh<BoxGeometry, MeshStandardMaterial>;
  readonly beacon: Mesh<ConeGeometry, MeshStandardMaterial>;
  readonly ring: Mesh<TorusGeometry, MeshBasicMaterial>;
}

interface WorkerParts {
  readonly mesh: Mesh<SphereGeometry, MeshStandardMaterial>;
  readonly target: Vector3;
}

const disposeLine = (line: Line): void => {
  line.geometry.dispose();
  for (const material of Array.isArray(line.material) ? line.material : [line.material]) material.dispose();
};

/** Narrows to a line with its declared geometry and material types, as `isMesh` does for a mesh. */
const isLine = (node: Object3D): node is Line => node instanceof Line;

/** Narrows to a mesh with its declared geometry and material types; `instanceof` alone gives `any` for both. */
const isMesh = (node: Object3D): node is Mesh => node instanceof Mesh;

/**
 * The shift floor in 3D: one station per item, the coordinator and helpers moving between them, and a
 * beacon over every parked decision. It draws what `FloorState` says and reports clicks; it decides nothing.
 */
export class FloorScene {
  readonly #renderer: WebGLRenderer;
  readonly #scene = new Scene();
  readonly #camera = new PerspectiveCamera(42, 1, 0.1, 200);
  readonly #controls: OrbitControls;
  readonly #stations = new Map<string, StationParts>();
  readonly #workers = new Map<string, WorkerParts>();
  readonly #raycaster = new Raycaster();
  readonly #resize: ResizeObserver;
  readonly #ground: Mesh<PlaneGeometry, MeshBasicMaterial>;
  readonly #grid: GridHelper;
  readonly #links = new Group();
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
    container.appendChild(this.#renderer.domElement);
    this.#scene.add(new AmbientLight(0xffffff, 0.7));
    const sun = new DirectionalLight(0xffffff, 1.1);
    sun.position.set(6, 12, 8);
    this.#scene.add(sun);
    // The ground is unlit, so it keeps the theme's own colour; a faint grid gives it depth.
    this.#ground = new Mesh(new PlaneGeometry(200, 200), new MeshBasicMaterial({ color: palette.ground }));
    this.#ground.rotation.x = -Math.PI / 2;
    this.#scene.add(this.#ground);
    this.#grid = new GridHelper(60, 30, palette.grid, palette.grid);
    this.#grid.position.y = 0.01;
    this.#scene.add(this.#grid);
    this.#scene.add(this.#links);
    this.#camera.position.set(0, 13, 13);
    this.#controls = new OrbitControls(this.#camera, this.#renderer.domElement);
    this.#controls.enableDamping = !reducedMotion;
    this.#controls.maxPolarAngle = Math.PI / 2.2;
    this.#resize = new ResizeObserver(() => { this.#fit(); });
    this.#resize.observe(container);
    this.#renderer.domElement.addEventListener("pointerdown", this.#press);
    this.#renderer.domElement.addEventListener("pointerup", this.#release);
    this.#fit();
    this.#loop();
  }

  /** Lays the stations out once, in rows, and points the camera at their middle. */
  setStations(stations: FloorState["stations"]): void {
    for (const parts of this.#stations.values()) this.#scene.remove(parts.group);
    this.#stations.clear();
    stations.forEach((station, index) => {
      const group = new Group();
      const row = Math.floor(index / STATIONS_PER_ROW);
      const column = index % STATIONS_PER_ROW;
      const width = Math.min(stations.length, STATIONS_PER_ROW);
      group.position.set((column - (width - 1) / 2) * SPACING, 0, (row + 1) * SPACING);
      const body = new Mesh(new BoxGeometry(1.8, 0.5, 1.8), new MeshStandardMaterial({ color: this.palette.station[station.state], roughness: 0.6 }));
      body.position.y = 0.25;
      body.userData = { pick: { kind: "station", itemId: station.itemId } satisfies FloorPick };
      group.add(body);
      const number = label(String(station.number), this.palette.label);
      number.position.set(0, 0.95, 0.95);
      group.add(number);
      const beacon = new Mesh(new ConeGeometry(0.28, 0.6, 16), new MeshStandardMaterial({ color: this.palette.decision, emissive: new Color(this.palette.decision), emissiveIntensity: 0.6 }));
      beacon.rotation.x = Math.PI;
      beacon.position.y = 2.1;
      beacon.visible = false;
      group.add(beacon);
      const ring = new Mesh(new TorusGeometry(1.45, 0.08, 8, 48), new MeshBasicMaterial({ color: this.palette.failed }));
      ring.rotation.x = -Math.PI / 2;
      ring.position.y = 0.05;
      ring.visible = false;
      ring.userData = { pick: { kind: "station", itemId: station.itemId } satisfies FloorPick };
      group.add(ring);
      this.#scene.add(group);
      this.#stations.set(station.itemId, { group, body, beacon, ring });
    });
    const rows = Math.ceil(stations.length / STATIONS_PER_ROW);
    this.#controls.target.set(0, 0, ((rows + 1) * SPACING) / 2 + SPACING / 2);
    this.#camera.position.set(0, 9 + rows * 2, this.#controls.target.z + 9 + rows * 2);
    this.#controls.update();
  }

  /** Shows the floor as it stood at one moment, at once: nothing here waits for an animation. */
  show(state: FloorState): void {
    this.#state = state;
    this.#paintStations(state);
    this.#drawLinks(state);
    this.#dropAbsentWorkers(state);
    const helpersAt = new Map<string, number>();
    for (const worker of state.workers) this.#placeWorker(worker, helpersAt);
    this.#ground.material.color.set(state.paused ? this.palette.paused : this.palette.ground);
  }

  #paintStations(state: FloorState): void {
    for (const station of state.stations) {
      const parts = this.#stations.get(station.itemId);
      if (parts === undefined) continue;
      parts.body.material.color.set(this.palette.station[station.state]);
      const [decisionId] = station.decisionIds;
      parts.beacon.visible = decisionId !== undefined;
      parts.beacon.userData = decisionId === undefined ? {} : { pick: { kind: "decision", decisionId } satisfies FloorPick };
      parts.ring.visible = station.failed;
      parts.ring.material.color.set(this.palette.failed);
    }
  }

  /** A line from each station that waits to every item it waits on, for as long as it waits. */
  #drawLinks(state: FloorState): void {
    for (const line of [...this.#links.children]) {
      this.#links.remove(line);
      if (isLine(line)) disposeLine(line);
    }
    for (const station of state.stations) {
      const to = this.#stations.get(station.itemId)?.group.position;
      for (const itemId of station.waitingOn) {
        const from = this.#stations.get(itemId)?.group.position;
        if (to === undefined || from === undefined) continue;
        const lift = (point: Vector3) => new Vector3(point.x, LINK_HEIGHT, point.z);
        this.#links.add(new Line(new BufferGeometry().setFromPoints([lift(from), lift(to)]), new LineBasicMaterial({ color: this.palette.link })));
      }
    }
  }

  #dropAbsentWorkers(state: FloorState): void {
    const present = new Set(state.workers.map((worker) => worker.id));
    for (const [id, parts] of this.#workers) {
      if (present.has(id)) continue;
      this.#scene.remove(parts.mesh);
      this.#workers.delete(id);
    }
  }

  /** Where a worker stands: beside its station, helpers side by side, or at the door when it has none. */
  #targetOf(worker: FloorWorker, station: StationParts | undefined, helpersAt: Map<string, number>): Vector3 {
    const target = station === undefined ? DOOR.clone() : station.group.position.clone();
    if (worker.role === COORDINATOR) target.x -= 0.6;
    else {
      const count = helpersAt.get(worker.itemId ?? "") ?? 0;
      helpersAt.set(worker.itemId ?? "", count + 1);
      target.x += 0.75 + count * 0.5;
    }
    target.y = WORKER_HEIGHT;
    return target;
  }

  #placeWorker(worker: FloorWorker, helpersAt: Map<string, number>): void {
    const station = worker.itemId === null ? undefined : this.#stations.get(worker.itemId);
    const target = this.#targetOf(worker, station, helpersAt);
    let parts = this.#workers.get(worker.id);
    if (parts === undefined) {
      const mesh = new Mesh(new SphereGeometry(worker.role === COORDINATOR ? 0.38 : 0.3, 24, 16), new MeshStandardMaterial({ roughness: 0.4 }));
      mesh.position.copy(target);
      mesh.userData = { pick: { kind: "worker", workerId: worker.id } satisfies FloorPick };
      this.#scene.add(mesh);
      parts = { mesh, target };
      this.#workers.set(worker.id, parts);
    }
    parts.target.copy(target);
    if (this.reducedMotion) parts.mesh.position.copy(target);
    parts.mesh.material.color.set(worker.state === WORKER_STATES.paused ? this.palette.paused : this.palette.worker[worker.role]);
    parts.mesh.visible = worker.state !== WORKER_STATES.away || station !== undefined;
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
    this.#scene.traverse((node: Object3D) => {
      if (isMesh(node)) {
        node.geometry.dispose();
        for (const material of Array.isArray(node.material) ? node.material : [node.material]) material.dispose();
      }
      if (isLine(node)) disposeLine(node);
      if (node instanceof Sprite) {
        node.material.map?.dispose();
        node.material.dispose();
      }
    });
    this.#renderer.dispose();
    this.#renderer.domElement.remove();
  }

  #fit(): void {
    const width = Math.max(1, this.container.clientWidth);
    const height = Math.max(1, this.container.clientHeight);
    this.#renderer.setSize(width, height);
    this.#camera.aspect = width / height;
    this.#camera.updateProjectionMatrix();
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
      const pick = (hit.object.userData as { pick?: FloorPick }).pick;
      if (pick !== undefined && hit.object.visible) {
        this.onPick(pick);
        return;
      }
    }
  }

  readonly #loop = (): void => {
    this.#frame = requestAnimationFrame(this.#loop);
    if (!this.reducedMotion) {
      for (const parts of this.#workers.values()) parts.mesh.position.lerp(parts.target, EASING);
      const pulse = 0.5 + Math.sin(performance.now() * BEACON_SPEED) * 0.3;
      for (const parts of this.#stations.values()) if (parts.beacon.visible) parts.beacon.material.emissiveIntensity = pulse;
    }
    this.#controls.update();
    this.#renderer.render(this.#scene, this.#camera);
  };
}

