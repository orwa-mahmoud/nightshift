import type * as Three from "three";
import type { Camera, Color, Object3D, Scene } from "three";
import { Mesh, Vector3 } from "three";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { type FloorPalette, type FloorPick, FloorScene } from "./floor-scene";
import type { FloorState } from "./replay";
import { COORDINATOR, STATION_STATES, WORKER_STATES } from "./replay";

const rendered: { scene: Scene | null; camera: Camera | null } = { scene: null, camera: null };

// jsdom has no WebGL: only the renderer is replaced, and it keeps what it was asked to draw.
vi.mock("three", async (importOriginal) => {
  const three = await importOriginal<typeof Three>();
  class Renderer {
    readonly domElement = document.createElement("canvas");
    readonly setPixelRatio = (): void => undefined;
    readonly setSize = (): void => undefined;
    render(scene: Scene, camera: Camera): void {
      rendered.scene = scene;
      rendered.camera = camera;
    }
    readonly dispose = (): void => undefined;
  }
  return { ...three, WebGLRenderer: Renderer };
});

const PALETTE: FloorPalette = {
  ground: "#101010",
  station: { waiting: "#202020", working: "#303030", done: "#404040", stopped: "#505050" },
  coordinator: "#606060",
  helper: "#707070",
  paused: "#808080",
  decision: "#909090",
  label: "#a0a0a0",
  grid: "#b0b0b0",
};
const WIDTH = 800;
const HEIGHT = 600;

const FIRST: FloorState["stations"][number] = { itemId: "a1", number: 1, title: "First", state: STATION_STATES.waiting, decisionId: null };
const SECOND: FloorState["stations"][number] = { itemId: "b2", number: 2, title: "Second", state: STATION_STATES.waiting, decisionId: null };
const STATIONS = [FIRST, SECOND];

const stateWith = (overrides: Partial<FloorState>): FloorState => ({ stations: STATIONS, workers: [], paused: false, ended: false, last: null, ...overrides });

const picked = (node: Object3D): FloorPick | undefined => (node.userData as { pick?: FloorPick }).pick;

const isMesh = (node: Object3D): node is Mesh => node instanceof Mesh;

const meshesWith = (match: (pick: FloorPick) => boolean): Mesh[] => {
  const found: Mesh[] = [];
  rendered.scene?.traverse((node) => {
    const pick = picked(node);
    if (isMesh(node) && pick !== undefined && match(pick)) found.push(node);
  });
  return found;
};

const colorOf = (mesh: Mesh): string => {
  const material = mesh.material;
  if (Array.isArray(material) || !("color" in material)) throw new Error("the mesh has no single coloured material");
  return `#${(material.color as Color).getHexString()}`;
};

/** Where on the screen a point of the scene is drawn, as the browser reports a pointer there. */
const screenPoint = (point: Vector3): { clientX: number; clientY: number } => {
  if (rendered.camera === null) throw new Error("nothing was drawn");
  const projected = point.clone().project(rendered.camera);
  return { clientX: ((projected.x + 1) / 2) * WIDTH, clientY: ((1 - projected.y) / 2) * HEIGHT };
};

describe("the floor scene", () => {
  let container: HTMLElement;
  let frames: FrameRequestCallback[];

  const open = (reducedMotion = false) => {
    const picks: FloorPick[] = [];
    const scene = new FloorScene(container, PALETTE, reducedMotion, (pick) => picks.push(pick));
    const canvas = container.querySelector("canvas");
    if (canvas === null) throw new Error("the scene drew no canvas");
    // The camera controls hold the pointer while it drags, which jsdom cannot do.
    Object.assign(canvas, { setPointerCapture: () => undefined, releasePointerCapture: () => undefined, hasPointerCapture: () => false });
    vi.spyOn(canvas, "getBoundingClientRect").mockReturnValue({ left: 0, top: 0, width: WIDTH, height: HEIGHT, right: WIDTH, bottom: HEIGHT, x: 0, y: 0, toJSON: () => ({}) });
    return { scene, picks, canvas };
  };

  const nextFrame = () => {
    const pending = frames.splice(0);
    for (const frame of pending) frame(performance.now());
  };

  beforeEach(() => {
    container = document.createElement("div");
    document.body.appendChild(container);
    frames = [];
    vi.stubGlobal("requestAnimationFrame", (callback: FrameRequestCallback) => frames.push(callback));
    vi.stubGlobal("cancelAnimationFrame", () => undefined);
    vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue(null);
  });

  afterEach(() => {
    container.remove();
    rendered.scene = null;
    rendered.camera = null;
    vi.unstubAllGlobals();
    vi.restoreAllMocks();
  });

  it("draws a station per item in its state's colour, and a beacon over a parked decision", () => {
    const { scene } = open();
    scene.setStations(STATIONS);
    scene.show(stateWith({ stations: [{ ...FIRST, state: STATION_STATES.done, decisionId: "d9" }, SECOND] }));
    nextFrame();
    const [first, second] = meshesWith((pick) => pick.kind === "station");
    expect(first && colorOf(first)).toBe(PALETTE.station.done);
    expect(second && colorOf(second)).toBe(PALETTE.station.waiting);
    const beacons = meshesWith((pick) => pick.kind === "decision");
    expect(beacons.map((beacon) => picked(beacon))).toEqual([{ kind: "decision", decisionId: "d9" }]);
    expect(beacons[0]?.visible).toBe(true);
  });

  it("places the coordinator and helpers at their stations, paused ones in the paused colour", () => {
    const { scene } = open(true);
    scene.setStations(STATIONS);
    scene.show(
      stateWith({
        paused: true,
        workers: [
          { id: COORDINATOR, role: "coordinator", itemId: "a1", state: WORKER_STATES.paused },
          { id: "helper-b2", role: "helper", itemId: "b2", state: WORKER_STATES.working },
        ],
      }),
    );
    nextFrame();
    const [coordinator] = meshesWith((pick) => pick.kind === "worker" && pick.workerId === COORDINATOR);
    const [helper] = meshesWith((pick) => pick.kind === "worker" && pick.workerId === "helper-b2");
    const [first, second] = meshesWith((pick) => pick.kind === "station");
    if (coordinator === undefined || helper === undefined || first?.parent == null || second?.parent == null) throw new Error("a worker or station is missing");
    expect(colorOf(coordinator)).toBe(PALETTE.paused);
    expect(colorOf(helper)).toBe(PALETTE.helper);
    expect(coordinator.position.z).toBeCloseTo(first.parent.position.z);
    expect(helper.position.x).toBeGreaterThan(second.parent.position.x);

    scene.show(stateWith({ workers: [{ id: COORDINATOR, role: "coordinator", itemId: null, state: WORKER_STATES.away }] }));
    expect(meshesWith((pick) => pick.kind === "worker" && pick.workerId === "helper-b2")).toEqual([]);
    expect(coordinator.visible).toBe(false);
  });

  it("moves a worker toward its station frame by frame unless motion is reduced", () => {
    const { scene } = open(false);
    scene.setStations(STATIONS);
    scene.show(stateWith({ workers: [{ id: COORDINATOR, role: "coordinator", itemId: null, state: WORKER_STATES.working }] }));
    nextFrame();
    const [coordinator] = meshesWith((pick) => pick.kind === "worker");
    if (coordinator === undefined) throw new Error("no coordinator is drawn");
    const atDoor = coordinator.position.clone();
    scene.show(stateWith({ workers: [{ id: COORDINATOR, role: "coordinator", itemId: "b2", state: WORKER_STATES.working }] }));
    nextFrame();
    const moved = coordinator.position.clone();
    expect(moved.distanceTo(atDoor)).toBeGreaterThan(0);
    nextFrame();
    expect(coordinator.position.distanceTo(atDoor)).toBeGreaterThan(moved.distanceTo(atDoor));
  });

  it("reports a click on a station, and ignores a drag of the camera", () => {
    const { scene, picks, canvas } = open(true);
    scene.setStations(STATIONS);
    scene.show(stateWith({}));
    nextFrame();
    const [, second] = meshesWith((pick) => pick.kind === "station");
    if (second === undefined) throw new Error("the second station is not drawn");
    const at = screenPoint(second.getWorldPosition(new Vector3()));
    canvas.dispatchEvent(new MouseEvent("pointerdown", at));
    canvas.dispatchEvent(new MouseEvent("pointerup", { clientX: at.clientX + 40, clientY: at.clientY }));
    expect(picks).toEqual([]);
    canvas.dispatchEvent(new MouseEvent("pointerdown", at));
    canvas.dispatchEvent(new MouseEvent("pointerup", at));
    expect(picks).toEqual([{ kind: "station", itemId: "b2" }]);
  });

  it("follows a new theme, and leaves nothing behind when it is closed", () => {
    const { scene } = open(true);
    scene.setStations(STATIONS);
    scene.show(stateWith({}));
    scene.repaint({ ...PALETTE, station: { ...PALETTE.station, waiting: "#c0c0c0" } });
    nextFrame();
    const [first] = meshesWith((pick) => pick.kind === "station");
    expect(first && colorOf(first)).toBe("#c0c0c0");
    scene.dispose();
    expect(container.querySelector("canvas")).toBeNull();
  });
});
