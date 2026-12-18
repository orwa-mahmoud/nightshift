import type * as Three from "three";
import type { Camera, Object3D, Scene } from "three";
import { Mesh, Vector3 } from "three";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { type FloorPalette, type FloorPick, FloorScene } from "./floor-scene";
import type { Cast } from "./cast";
import { STATION_STATES } from "./replay";
import type { Actor, Paper, Stage } from "./stage";

const rendered: { scene: Scene | null; camera: Camera | null } = { scene: null, camera: null };

// jsdom has no WebGL: only the renderer is replaced, and it keeps what it was asked to draw.
vi.mock("three", async (importOriginal) => {
  const three = await importOriginal<typeof Three>();
  class Renderer {
    readonly domElement = document.createElement("canvas");
    readonly shadowMap = {};
    readonly setPixelRatio = (): void => undefined;
    readonly setSize = (): void => undefined;
    render(scene: Scene, camera: Camera): void {
      scene.updateMatrixWorld(true);
      camera.updateMatrixWorld(true);
      rendered.scene = scene;
      rendered.camera = camera;
    }
    readonly dispose = (): void => undefined;
  }
  return { ...three, WebGLRenderer: Renderer };
});

const PALETTE: FloorPalette = {
  station: { waiting: "#202020", blocked: "#212121", working: "#303030", review: "#313131", done: "#404040", stopped: "#505050" },
  paused: "#808080",
  decision: "#909090",
  failed: "#c00000",
};
const WIDTH = 800;
const HEIGHT = 600;
const FRAME_MS = 50;

const paper = (itemId: string, number: number): Paper => ({ itemId, number, title: itemId, state: STATION_STATES.waiting, failed: false, decisionIds: [], after: [], holders: [], left: null });
const FIRST = paper("a1", 1);
const SECOND = paper("b2", 2);

const OPUS = { id: "claude/Opus#1", host: "claude", name: "Opus", colour: "#aa3300", subagent: false, twin: null };
const GROK = { id: "cursor/Grok#1", host: "cursor", name: "Grok", colour: "#0033aa", subagent: false, twin: null };
const GPT = { id: "codex/GPT#1", host: "codex", name: "GPT", colour: "#11aa77", subagent: false, twin: null };
const CAST: Cast = { figures: [OPUS, GROK], turns: [], slots: 2 };
const opus = (papers: readonly string[]): Actor => ({ reads: false, figureId: OPUS.id, workerId: "coordinator", coordinates: true, slot: 0, papers, asleep: papers.length === 0, waits: false });
const grok = (itemId: string | null): Actor => ({ reads: false, figureId: GROK.id, workerId: itemId === null ? null : `helper-${itemId}`, coordinates: false, slot: itemId === null ? null : 1, papers: itemId === null ? [] : [itemId], asleep: itemId === null, waits: false });
/** Opus has the second item in hand and Grok sleeps on the bench. */
const ALONE: Stage = { decisionIds: [], notedBy: new Map(), departures: [], papers: [FIRST, { ...SECOND, state: STATION_STATES.working, holders: [OPUS.id] }], actors: [opus(["b2"]), grok(null)], paused: false };
/** Grok has taken the second item over. */
const HELPED: Stage = { decisionIds: [], notedBy: new Map(), departures: [], papers: [FIRST, { ...SECOND, state: STATION_STATES.working, holders: [GROK.id] }], actors: [opus([]), grok("b2")], paused: false };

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

/** Where on the screen a point of the scene is drawn, as the browser reports a pointer there. */
const screenPoint = (point: Vector3): { clientX: number; clientY: number } => {
  if (rendered.camera === null) throw new Error("nothing was drawn");
  const projected = point.clone().project(rendered.camera);
  return { clientX: ((projected.x + 1) / 2) * WIDTH, clientY: ((1 - projected.y) / 2) * HEIGHT };
};

describe("the floor scene", () => {
  let container: HTMLElement;
  let frames: FrameRequestCallback[];
  let now = 0;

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
    now += FRAME_MS;
    const pending = frames.splice(0);
    for (const frame of pending) frame(performance.now());
  };

  beforeEach(() => {
    container = document.createElement("div");
    document.body.appendChild(container);
    frames = [];
    now = 0;
    vi.spyOn(performance, "now").mockImplementation(() => now);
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

  const build = (scene: FloorScene) => { scene.build(ALONE.papers, CAST, (figure) => figure.name ?? ""); };

  const click = (canvas: HTMLCanvasElement, node: Object3D | undefined) => {
    if (node === undefined) throw new Error("it is not drawn");
    const at = screenPoint(node.getWorldPosition(new Vector3()));
    canvas.dispatchEvent(new MouseEvent("pointerdown", at));
    canvas.dispatchEvent(new MouseEvent("pointerup", at));
  };
  const paperOf = (itemId: string) => meshesWith((pick) => pick.kind === "station" && pick.itemId === itemId)[0];
  const bodyOf = (workerId: string) => meshesWith((pick) => pick.kind === "worker" && pick.workerId === workerId)[0];
  const placeOf = (workerId: string) => bodyOf(workerId)?.getWorldPosition(new Vector3()) ?? new Vector3(Number.NaN);

  it("opens an item from its paper on the board, and ignores a drag of the camera", () => {
    const { scene, picks, canvas } = open(true);
    build(scene);
    scene.show(ALONE, false);
    nextFrame();
    const sheet = paperOf("a1");
    if (sheet === undefined) throw new Error("the first paper is not drawn");
    const at = screenPoint(sheet.getWorldPosition(new Vector3()));
    canvas.dispatchEvent(new MouseEvent("pointerdown", at));
    canvas.dispatchEvent(new MouseEvent("pointerup", { clientX: at.clientX + 40, clientY: at.clientY }));
    expect(picks).toEqual([]);
    click(canvas, sheet);
    expect(picks).toEqual([{ kind: "station", itemId: "a1" }]);
  });

  it("opens a worker from its figure and a decision from the note on its item's paper", () => {
    const { scene, picks, canvas } = open(true);
    build(scene);
    scene.show({ ...HELPED, papers: [{ ...FIRST, decisionIds: ["k7qm"] }, ...HELPED.papers.slice(1)] }, false);
    nextFrame();
    click(canvas, meshesWith((pick) => pick.kind === "decision")[0]);
    click(canvas, bodyOf("helper-b2"));
    expect(picks).toEqual([
      { kind: "decision", decisionId: "k7qm" },
      { kind: "worker", workerId: "helper-b2" },
    ]);
  });

  it("walks a helper from the bench to its desk, and is busy until it sits where a jump to that moment puts it", () => {
    const jumped = open();
    build(jumped.scene);
    jumped.scene.show(HELPED, false);
    nextFrame();
    const seat = placeOf("helper-b2");
    jumped.scene.dispose();
    frames = [];

    const { scene } = open();
    build(scene);
    scene.show(ALONE, false);
    nextFrame();
    expect(scene.busy).toBe(false);
    scene.show(HELPED, true);
    nextFrame();
    expect(scene.busy).toBe(true);
    const setOut = placeOf("helper-b2").distanceTo(seat);
    for (let frame = 0; frame < 600 && scene.busy; frame += 1) nextFrame();
    expect(scene.busy).toBe(false);
    expect(setOut).toBeGreaterThan(1);
    expect(placeOf("helper-b2").distanceTo(seat)).toBeLessThan(0.05);
  });

  it("pins a run question, opens it from the board, and clears it on a seek", () => {
    const { scene, picks, canvas } = open();
    build(scene);
    scene.show(ALONE, false);
    scene.show({ ...ALONE, decisionIds: ["q"], notedBy: new Map([["q", OPUS.id]]) }, true);
    expect(scene.busy).toBe(true);
    for (let frame = 0; frame < 600 && scene.busy; frame++) nextFrame();
    const notes: Object3D[] = [];
    rendered.scene?.traverse((node) => { if (picked(node)?.kind === "decision") notes.push(node); });
    expect(notes).toHaveLength(1);
    click(canvas, notes[0]);
    expect(picks).toEqual([{ kind: "decision", decisionId: "q" }]);
    scene.show(ALONE, false);
    nextFrame();
    click(canvas, notes[0]);
    expect(picks).toHaveLength(1);
    scene.dispose();
  });

  it("keeps following on a click and gives the camera to a drag or zoom", () => {
    const { scene, canvas } = open();
    build(scene);
    scene.show(ALONE, false);
    const manual = vi.fn();
    scene.onManualCamera = manual;
    scene.direct(true);
    nextFrame();
    click(canvas, paperOf("a1"));
    expect(manual).not.toHaveBeenCalled();
    canvas.dispatchEvent(new MouseEvent("pointerdown", { clientX: 5 }));
    canvas.dispatchEvent(new MouseEvent("pointermove", { clientX: 48 }));
    canvas.dispatchEvent(new MouseEvent("pointerup", { clientX: 48 }));
    expect(manual).toHaveBeenCalledTimes(1);
    scene.direct(true);
    canvas.dispatchEvent(new WheelEvent("wheel", { deltaY: 8 }));
    expect(manual).toHaveBeenCalledTimes(2);
    scene.dispose();
  });

  it.each(["out-of-usage", "signed-out", "crashed", "stuck", "taken-off"] as const)("carries on to the same floor a jump shows when a helper leaves (%s) and another takes its item, its paper never off a desk", (reason) => {
    const departure = { id: "left", workerId: "helper-b2", itemId: "b2", reason, said: null, at: 1, figureId: GROK.id, slot: 1, takenBy: null };
    const cast: Cast = { ...CAST, figures: [...CAST.figures, GPT] };
    const bench = { ...grok(null), figureId: GPT.id };
    const helped: Stage = { ...HELPED, actors: [...HELPED.actors, bench] };
    const left: Stage = { ...helped, papers: [FIRST, { ...SECOND, state: STATION_STATES.working, left: { figureId: GROK.id, slot: 1 } }], actors: [opus([]), grok(null), bench], departures: [departure] };
    const taken: Stage = { ...left, papers: [FIRST, { ...SECOND, state: STATION_STATES.working, holders: [GPT.id] }], actors: [opus([]), grok(null), { ...grok("b2"), figureId: GPT.id }], departures: [{ ...departure, takenBy: GPT.id }] };
    /** The screens on show with the item on them: the one on the empty desk, then that of whoever took over. */
    const screens = () => meshesWith((pick) => pick.kind === "station" && pick.itemId === "b2").filter((mesh) => mesh.getWorldPosition(new Vector3()).z > -1).length;
    const play = (scene: FloorScene) => { for (let frame = 0; frame < 1200 && scene.busy; frame += 1) nextFrame(); };

    const jumped = open();
    jumped.scene.build(left.papers, cast, (figure) => figure.name ?? "");
    jumped.scene.show(taken, false);
    nextFrame();
    const seat = placeOf("helper-b2");
    jumped.scene.dispose();
    frames = [];

    const { scene } = open();
    scene.build(left.papers, cast, (figure) => figure.name ?? "");
    scene.show(helped, false);
    nextFrame();
    scene.show(left, true);
    play(scene);
    expect(scene.busy).toBe(false);
    expect(screens()).toBe(1);
    scene.show(taken, true);
    play(scene);
    nextFrame();
    expect(scene.busy).toBe(false);
    expect(screens()).toBe(1);
    expect(placeOf("helper-b2").distanceTo(seat)).toBeLessThan(0.05);
    scene.dispose();
  });

  it("puts everyone in place at once for a person who asked for less motion", () => {
    const { scene } = open(true);
    build(scene);
    scene.show(ALONE, true);
    scene.show(HELPED, true);
    expect(scene.busy).toBe(false);
  });
});
