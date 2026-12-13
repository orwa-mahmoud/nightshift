import type * as Three from "three";
import type { Camera, Object3D, Scene } from "three";
import { Line, LineBasicMaterial, Mesh, MeshStandardMaterial, Vector3 } from "three";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { type FloorPalette, type FloorPick, FloorScene } from "./floor-scene";
import type { FloorState } from "./replay";
import { STATION_STATES } from "./replay";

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
  station: { waiting: "#202020", blocked: "#212121", working: "#303030", review: "#313131", done: "#404040", stopped: "#505050" },
  worker: { coordinator: "#606060", helper: "#707070", review: "#717171", attempt: "#727272", judge: "#737373" },
  paused: "#808080",
  decision: "#909090",
  failed: "#c00000",
  link: "#c0c0c0",
  label: "#a0a0a0",
  grid: "#b0b0b0",
};
const WIDTH = 800;
const HEIGHT = 600;

const station = (itemId: string, number: number): FloorState["stations"][number] => ({
  itemId,
  number,
  title: itemId,
  state: STATION_STATES.waiting,
  decisionIds: [],
  waitingOn: [],
  failed: false,
  tries: 0,
  returns: 0,
  since: null,
});
const FIRST = station("a1", 1);
const SECOND = station("b2", 2);
const STATIONS = [FIRST, SECOND];

const stateWith = (overrides: Partial<FloorState>): FloorState => ({ stations: STATIONS, workers: [], decisionIds: [], paused: false, ended: false, last: null, ...overrides });

const picked = (node: Object3D): FloorPick | undefined => (node.userData as { pick?: FloorPick }).pick;

const isMesh = (node: Object3D): node is Mesh => node instanceof Mesh;
const isLine = (node: Object3D): node is Line => node instanceof Line;

const meshesWith = (match: (pick: FloorPick) => boolean): Mesh[] => {
  const found: Mesh[] = [];
  rendered.scene?.traverse((node) => {
    const pick = picked(node);
    if (isMesh(node) && pick !== undefined && match(pick)) found.push(node);
  });
  return found;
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

  it("reports a click on a station, and ignores a drag of the camera", () => {
    const { scene, picks, canvas } = open(true);
    scene.setStations(STATIONS);
    scene.show(stateWith({}));
    nextFrame();
    const [second] = meshesWith((pick) => pick.kind === "station" && pick.itemId === "b2");
    if (second === undefined) throw new Error("the second station is not drawn");
    const at = screenPoint(second.getWorldPosition(new Vector3()));
    canvas.dispatchEvent(new MouseEvent("pointerdown", at));
    canvas.dispatchEvent(new MouseEvent("pointerup", { clientX: at.clientX + 40, clientY: at.clientY }));
    expect(picks).toEqual([]);
    canvas.dispatchEvent(new MouseEvent("pointerdown", at));
    canvas.dispatchEvent(new MouseEvent("pointerup", at));
    expect(picks).toEqual([{ kind: "station", itemId: "b2" }]);
  });

  const click = (canvas: HTMLCanvasElement, node: Object3D) => {
    const at = screenPoint(node.getWorldPosition(new Vector3()));
    canvas.dispatchEvent(new MouseEvent("pointerdown", at));
    canvas.dispatchEvent(new MouseEvent("pointerup", at));
  };

  it("paints a change at once, with no frame drawn in between", () => {
    const { scene } = open();
    scene.setStations(STATIONS);
    scene.show(stateWith({ stations: [{ ...FIRST, state: STATION_STATES.done }, SECOND] }));
    const [first] = meshesWith((pick) => pick.kind === "station" && pick.itemId === "a1");
    if (first === undefined || !(first.material instanceof MeshStandardMaterial)) throw new Error("the first station is not drawn");
    expect(`#${first.material.color.getHexString()}`).toBe(PALETTE.station.done);
  });

  it("rings a failed station, and a click on the ring opens that station", () => {
    const { scene, picks, canvas } = open(true);
    scene.setStations(STATIONS);
    scene.show(stateWith({ stations: [FIRST, { ...SECOND, failed: true }] }));
    nextFrame();
    const rings = meshesWith((pick) => pick.kind === "station" && pick.itemId === "b2").filter((mesh) => mesh.visible && mesh.position.y < 0.1);
    expect(rings).toHaveLength(1);
    const [ring] = rings;
    if (ring === undefined) throw new Error("no ring");
    // A point on the ring itself, clear of the station's body.
    const edge = screenPoint(ring.getWorldPosition(new Vector3()).add(new Vector3(1.45, 0, 0)));
    canvas.dispatchEvent(new MouseEvent("pointerdown", edge));
    canvas.dispatchEvent(new MouseEvent("pointerup", edge));
    expect(picks).toEqual([{ kind: "station", itemId: "b2" }]);
  });

  it("draws a line to each item a station waits on, only while it waits", () => {
    const { scene } = open(true);
    scene.setStations(STATIONS);
    const lines = () => {
      const found: Line[] = [];
      rendered.scene?.traverse((node) => {
        if (isLine(node) && node.material instanceof LineBasicMaterial && `#${node.material.color.getHexString()}` === PALETTE.link) found.push(node);
      });
      return found;
    };
    scene.show(stateWith({ stations: [FIRST, { ...SECOND, state: STATION_STATES.blocked, waitingOn: ["a1"] }] }));
    nextFrame();
    expect(lines()).toHaveLength(1);
    scene.show(stateWith({}));
    nextFrame();
    expect(lines()).toHaveLength(0);
  });

  it("opens a decision from its beacon and a reviewer from its figure", () => {
    const { scene, picks, canvas } = open(true);
    scene.setStations(STATIONS);
    scene.show(
      stateWith({
        stations: [{ ...FIRST, decisionIds: ["k7qm"] }, { ...SECOND, state: STATION_STATES.review }],
        workers: [{ id: "review-b2", role: "review", lane: null, itemId: "b2", state: "working" }],
      }),
    );
    nextFrame();
    const [beacon] = meshesWith((pick) => pick.kind === "decision");
    const [reviewer] = meshesWith((pick) => pick.kind === "worker");
    if (beacon === undefined || reviewer === undefined) throw new Error("the beacon or the reviewer is not drawn");
    click(canvas, beacon);
    click(canvas, reviewer);
    expect(picks).toEqual([
      { kind: "decision", decisionId: "k7qm" },
      { kind: "worker", workerId: "review-b2" },
    ]);
  });
});
