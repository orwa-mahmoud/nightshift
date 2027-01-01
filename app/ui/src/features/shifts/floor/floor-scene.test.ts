import type * as Three from "three";
import type { Camera, Scene } from "three";
import { Mesh, Object3D, Vector3 } from "three";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { type FloorPalette, type FloorPick, FloorScene } from "./floor-scene";
import { type Cast, castOf } from "./cast";
import { floorAt, STATION_STATES } from "./replay";
import { LEAD_DESK, type StandingDesk } from "./seating";
import { SIX_EVENTS, SIX_ITEMS } from "./six-shifts.fixture";
import { type Actor, type Paper, type Stage, stageAt } from "./stage";

/** Every scene drawn so far, in the order each was first drawn. */
const scenes: Scene[] = [];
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
      if (!scenes.includes(scene)) scenes.push(scene);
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

const OPUS = { id: "claude/Opus#1", host: "claude", connection: null, name: "Opus", colour: "#aa3300", subagent: false, twin: null };
const GROK = { id: "cursor/Grok#1", host: "cursor", connection: null, name: "Grok", colour: "#0033aa", subagent: false, twin: null };
const GPT = { id: "codex/GPT#1", host: "codex", connection: null, name: "GPT", colour: "#11aa77", subagent: false, twin: null };
const ITEM = "b2";
const desk = (id: string, place: number, near = 1, far = 0): StandingDesk => ({ id, itemId: id === LEAD_DESK ? null : id, place, near, far, chairs: new Map() });
const [LEAD, SHARED] = [desk(LEAD_DESK, 0), desk(ITEM, 1)];
const CAST: Cast = { figures: [OPUS, GROK], turns: [], seats: [], helpers: [], seating: { moments: [], places: [{ near: 1, far: 0, contested: false }, { near: 3, far: 2, contested: true }] } };
const chair = (deskId: string) => ({ deskId, side: "near", index: 0, since: 0 }) as const;
const opus = (papers: readonly string[]): Actor => ({ reads: false, figureId: OPUS.id, workerId: "coordinator", role: "coordinator", number: null, character: null, coordinates: true, seat: chair(papers[0] ?? LEAD_DESK), papers, asleep: papers.length === 0, waits: false, bandaged: false });
const onBench = (figureId: string): Actor => ({ reads: false, figureId, workerId: null, role: null, number: null, character: null, coordinates: false, seat: null, papers: [], asleep: true, waits: false, bandaged: false });
const builds = (figureId: string): Actor => ({ ...onBench(figureId), workerId: `builder-${ITEM}`, role: "builder", seat: chair(ITEM), papers: [ITEM], asleep: false });
/** Opus has the second item in hand and Grok sleeps on the bench. */
const ALONE: Stage = { decisionIds: [], notedBy: new Map(), departures: [], papers: [FIRST, { ...SECOND, state: STATION_STATES.working, holders: [OPUS.id] }], actors: [opus([ITEM]), onBench(GROK.id)], desks: [SHARED], paused: false };
/** Opus sits at its own desk with nothing in hand, and nobody has taken the second item yet. */
const ALONE_AT_LEAD: Stage = { ...ALONE, papers: [FIRST, SECOND], actors: [opus([]), onBench(GROK.id)], desks: [LEAD] };
/** Grok has taken the second item over. */
const HELPED: Stage = { ...ALONE, papers: [FIRST, { ...SECOND, state: STATION_STATES.working, holders: [GROK.id] }], actors: [opus([]), builds(GROK.id)], desks: [LEAD, SHARED] };

const picked = (node: Object3D): FloorPick | undefined => (node.userData as { pick?: FloorPick }).pick;

const isMesh = (node: Object3D): node is Mesh => node instanceof Mesh;

/** Shown, with everything it belongs to. */
const isSeen = (node: Object3D | null): boolean => node === null || (node.visible && isSeen(node.parent));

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
    Object.defineProperties(container, { clientWidth: { value: WIDTH }, clientHeight: { value: HEIGHT } });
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
    scenes.length = 0;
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
    click(canvas, bodyOf("builder-b2"));
    expect(picks).toEqual([
      { kind: "decision", decisionId: "k7qm" },
      { kind: "worker", workerId: "builder-b2" },
    ]);
  });

  it("walks a helper from the bench to its desk, and is busy until it sits where a jump to that moment puts it", () => {
    const jumped = open();
    build(jumped.scene);
    jumped.scene.show(HELPED, false);
    nextFrame();
    const seat = placeOf("builder-b2");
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
    const setOut = placeOf("builder-b2").distanceTo(seat);
    for (let frame = 0; frame < 600 && scene.busy; frame += 1) nextFrame();
    expect(scene.busy).toBe(false);
    expect(setOut).toBeGreaterThan(1);
    expect(placeOf("builder-b2").distanceTo(seat)).toBeLessThan(0.05);
  });

  it("puts everyone in place while nobody sees the page, so no walk of the night waits for the person to come back", () => {
    const { scene } = open();
    build(scene);
    scene.show(ALONE, false);
    nextFrame();
    const hidden = vi.spyOn(document, "hidden", "get").mockReturnValue(true);
    for (const stage of [HELPED, ALONE, HELPED]) scene.show(stage, true);
    hidden.mockReturnValue(false);
    document.dispatchEvent(new Event("visibilitychange"));
    nextFrame();
    expect(scene.busy).toBe(false);
    expect(bodyOf("builder-b2")).toBeDefined();
    scene.show(ALONE, true);
    expect(scene.busy).toBe(true);
    scene.dispose();
  });

  it("leaves a desk for whoever rolls it in, though the next moment comes before they do", () => {
    const { scene } = open();
    build(scene);
    scene.show(ALONE_AT_LEAD, false);
    nextFrame();
    scene.show(HELPED, true);
    nextFrame();
    scene.show({ ...HELPED }, true);
    for (let frame = 0; frame < 3; frame += 1) nextFrame();
    expect(meshesWith((pick) => pick.kind === "station" && pick.itemId === ITEM).filter((mesh) => mesh.name === "screen" && isSeen(mesh))).toHaveLength(0);
    for (let frame = 0; frame < 600 && scene.busy; frame += 1) nextFrame();
    expect(meshesWith((pick) => pick.kind === "station" && pick.itemId === ITEM).filter((mesh) => mesh.name === "screen" && isSeen(mesh))).toHaveLength(1);
    scene.dispose();
  });

  it("pins a shift question, opens it from the board, and clears it on a seek", () => {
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
    const departure = { id: "left", workerId: "builder-b2", itemId: "b2", reason, said: null, at: 1, figureId: GROK.id, chair: chair(ITEM), takenBy: null };
    const cast: Cast = { ...CAST, figures: [...CAST.figures, GPT] };
    const bench = onBench(GPT.id);
    const helped: Stage = { ...HELPED, actors: [...HELPED.actors, bench] };
    const left: Stage = { ...helped, papers: [FIRST, { ...SECOND, state: STATION_STATES.working, left: { figureId: GROK.id, chair: chair(ITEM) } }], actors: [opus([]), onBench(GROK.id), bench], departures: [departure] };
    const taken: Stage = { ...left, papers: [FIRST, { ...SECOND, state: STATION_STATES.working, holders: [GPT.id] }], actors: [opus([]), onBench(GROK.id), builds(GPT.id)], departures: [{ ...departure, takenBy: GPT.id }] };
    /** The screens on show with the item on them: the one on the empty desk, then that of whoever took over. */
    const screens = () => meshesWith((pick) => pick.kind === "station" && pick.itemId === "b2").filter((mesh) => mesh.getWorldPosition(new Vector3()).z > -1).length;
    const play = (scene: FloorScene) => { for (let frame = 0; frame < 1200 && scene.busy; frame += 1) nextFrame(); };

    const jumped = open();
    jumped.scene.build(left.papers, cast, (figure) => figure.name ?? "");
    jumped.scene.show(taken, false);
    nextFrame();
    const seat = placeOf("builder-b2");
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
    expect(placeOf("builder-b2").distanceTo(seat)).toBeLessThan(0.05);
    scene.dispose();
  });

  it.each([["crashed", true], ["out-of-usage", false]] as const)("bandages the head of a helper that comes back after it left (%s): %s", (reason, bandaged) => {
    const departure = { id: "left", workerId: "builder-b2", itemId: ITEM, reason, said: null, at: 1, figureId: GROK.id, chair: chair(ITEM), takenBy: null };
    const left: Stage = { ...HELPED, papers: [FIRST, { ...SECOND, state: STATION_STATES.working, left: { figureId: GROK.id, chair: chair(ITEM) } }], actors: [opus([]), { ...onBench(GROK.id), bandaged }], departures: [departure] };
    const bandages = (): number => {
      let seen = 0;
      rendered.scene?.traverse((node) => { if (node.name === "bandage" && isSeen(node)) seen += 1; });
      return seen;
    };
    const { scene } = open();
    scene.build(HELPED.papers, CAST, (figure) => figure.name ?? "");
    scene.show(HELPED, false);
    nextFrame();
    scene.show(left, true);
    nextFrame();
    expect(bandages()).toBe(0);
    for (let frame = 0; frame < 1200 && scene.busy; frame += 1) nextFrame();
    nextFrame();
    expect(bandages()).toBe(bandaged ? 1 : 0);
    scene.show(HELPED, false);
    nextFrame();
    expect(bandages()).toBe(0);
    scene.show(left, false);
    nextFrame();
    expect(bandages()).toBe(bandaged ? 1 : 0);
    scene.dispose();
  });

  /** A Reviewer and two more Builders joined Grok at the item's desk. */
  const CROWD = ["attempt2", "attempt3", "review"];
  const crowded = (): { readonly cast: Cast; readonly stage: Stage } => {
    const extras = CROWD.map((role, index) => ({ ...GPT, id: `codex/GPT#${String(index + 1)}` }));
    const actors = extras.map((figure, index): Actor => ({ ...builds(figure.id), workerId: `${CROWD[index] ?? ""}-${ITEM}`, role: index === 2 ? "reviewer" : "builder", number: index === 2 ? null : index + 2, reads: index === 2, seat: { deskId: ITEM, side: index === 2 ? "far" : "near", index: index === 2 ? 0 : index + 1, since: 0 } }));
    return { cast: { ...CAST, figures: [...CAST.figures, ...extras] }, stage: { ...HELPED, actors: [...HELPED.actors, ...actors], desks: [LEAD, desk(ITEM, 1, 3, 1)] } };
  };

  it("walks those who join an item to their own chairs round the desk already there, where a jump puts them", () => {
    const { cast, stage } = crowded();
    const before: Stage = { ...stage, actors: [...HELPED.actors, ...cast.figures.slice(2).map((figure) => onBench(figure.id))], desks: HELPED.desks };
    const { scene } = open();
    scene.build(stage.papers, cast, (figure) => figure.name ?? "");
    scene.show(stage, false);
    nextFrame();
    const screens = () => meshesWith((pick) => pick.kind === "station" && pick.itemId === ITEM).filter((mesh) => mesh.getWorldPosition(new Vector3()).z > -1).length;
    expect(screens()).toBe(3);
    const everyone = [`builder-${ITEM}`, ...CROWD.map((role) => `${role}-${ITEM}`)];
    const jumped = everyone.map(placeOf);
    // Back before they came, the desk is as small as it was then.
    scene.show(before, false);
    nextFrame();
    expect(screens()).toBe(1);
    scene.show(stage, true);
    expect(scene.figureOf(`reviewer-${ITEM}`)).toBeUndefined();
    for (let frame = 0; frame < 1200 && scene.busy; frame += 1) nextFrame();
    nextFrame();
    everyone.forEach((worker, index) => { expect(placeOf(worker).distanceTo(jumped[index] ?? new Vector3(Number.NaN))).toBeLessThan(0.05); });
    const [planned] = scene.plan?.desks.filter((each) => each.itemId === ITEM) ?? [];
    expect(planned?.seats.map((seat) => seat.agentId).toSorted()).toEqual(everyone.toSorted());
    for (const seat of planned?.seats ?? []) {
      const { x, z } = placeOf(seat.agentId);
      expect(Math.hypot(x - seat.at.x, z - seat.at.z)).toBeLessThan(0.05);
    }
    scene.dispose();
  });

  it("acts a whole shift out moment by moment, and ends each one as a jump to it shows it", () => {
    const at = (event: { readonly at: string }) => Date.parse(event.at);
    const cast = castOf(SIX_EVENTS, [], { host: "claude", connection: null, model: "claude-opus-5-5" });
    const moments = [...new Set(SIX_EVENTS.map(at))].map((time) => stageAt(floorAt(SIX_ITEMS, SIX_EVENTS, time), cast, time));
    const [played, jumped] = [open(), open()];
    const [first] = moments;
    if (first === undefined) throw new Error("the shift has no moments");
    for (const { scene } of [played, jumped]) scene.build(first.papers, cast, (figure) => figure.name ?? "");
    const signs = () => meshesWith((pick) => pick.kind === "station").filter((mesh) => isSeen(mesh)).length;
    moments.forEach((stage, index) => {
      played.scene.show(stage, index > 0);
      jumped.scene.show(stage, false);
      for (let frame = 0; frame < 2400 && played.scene.busy; frame += 1) nextFrame();
      expect(played.scene.busy).toBe(false);
      for (let frame = 0; frame < 20; frame += 1) nextFrame();
      const drawn = scenes.map((scene) => {
        rendered.scene = scene;
        return { signs: signs(), figures: stage.actors.filter((actor) => actor.workerId !== null).map((actor) => placeOf(actor.workerId ?? "")) };
      });
      expect(drawn[0]?.signs).toBe(drawn[1]?.signs);
      drawn[0]?.figures.forEach((place, figure) => { expect(place.distanceTo(drawn[1]?.figures[figure] ?? new Vector3(Number.NaN))).toBeLessThan(0.05); });
    });
    for (const { scene } of [played, jumped]) scene.dispose();
  });

  describe("in a room built again for more people", () => {
    const LARGER: Cast = { figures: [...CAST.figures, GPT, { ...GPT, id: "codex/GPT#2" }], turns: [], seats: [], helpers: [], seating: { moments: [], places: [...CAST.seating.places, { near: 2, far: 1, contested: true }, { near: 1, far: 0, contested: false }] } };
    const builder = `builder-${ITEM}`;
    /** Where something is from the plan on the wall, which stays where it hangs. */
    const fromPlan = (place: Vector3): Vector3 => place.sub(paperOf("a1")?.getWorldPosition(new Vector3()) ?? new Vector3(Number.NaN));
    const screenOf = (itemId: string): Vector3 => meshesWith((pick) => pick.kind === "station" && pick.itemId === itemId).find((mesh) => mesh.name === "screen")?.getWorldPosition(new Vector3()) ?? new Vector3(Number.NaN);
    const rebuild = (scene: FloorScene) => { scene.build(HELPED.papers, LARGER, (figure) => figure.name ?? ""); };

    /** The place a jump puts the Builder in, in the larger room. */
    const jumpedTo = (): Vector3 => {
      const { scene } = open();
      rebuild(scene);
      scene.show(HELPED, false);
      nextFrame();
      const place = placeOf(builder);
      scene.dispose();
      frames = [];
      return place;
    };
    /** A room for two, with the Builder at work in it. */
    const small = (reducedMotion = false): FloorScene => {
      const { scene } = open(reducedMotion);
      build(scene);
      scene.show(HELPED, false);
      nextFrame();
      return scene;
    };

    it("rolls a desk from where it stood, whoever sits at it on its chair, to where a jump puts them", () => {
      const seat = jumpedTo();
      const scene = small();
      const before = fromPlan(placeOf(builder));
      const chairTo = placeOf(builder).sub(screenOf(ITEM));
      const plan = screenPoint(paperOf("a1")?.getWorldPosition(new Vector3()) ?? new Vector3(Number.NaN));
      rebuild(scene);
      scene.show(HELPED, true);
      nextFrame();
      expect(placeOf(builder).distanceTo(seat)).toBeGreaterThan(1);
      expect(scene.figureOf(builder)).toBeUndefined();
      const seen = screenPoint(paperOf("a1")?.getWorldPosition(new Vector3()) ?? new Vector3(Number.NaN));
      expect(Math.hypot(seen.clientX - plan.clientX, seen.clientY - plan.clientY)).toBeLessThan(1);
      let last = before;
      for (let frame = 0; frame < 100 && scene.figureOf(builder) === undefined; frame += 1) {
        const place = fromPlan(placeOf(builder));
        expect(place.distanceTo(last)).toBeLessThan(0.5);
        expect(placeOf(builder).sub(screenOf(ITEM)).distanceTo(chairTo)).toBeLessThan(0.05);
        last = place;
        nextFrame();
      }
      expect(scene.figureOf(builder)).toBeDefined();
      expect(placeOf(builder).distanceTo(seat)).toBeLessThan(0.05);
      scene.dispose();
    });

    it.each([["stands already", ALONE], ["is still to be rolled in", ALONE_AT_LEAD]])("finishes a walk that was under way to a desk that %s", (_, start) => {
      const seat = jumpedTo();
      const { scene } = open();
      build(scene);
      scene.show(start, false);
      nextFrame();
      scene.show(HELPED, true);
      for (let frame = 0; frame < 20; frame += 1) nextFrame();
      let walker = fromPlan(placeOf(builder));
      rebuild(scene);
      scene.show(HELPED, true);
      let rolled: Vector3 | null = null;
      for (let frame = 0; frame < 600 && (frame === 0 || scene.busy); frame += 1) {
        nextFrame();
        const [now, stands] = [fromPlan(placeOf(builder)), screenOf(ITEM)];
        expect(now.distanceTo(walker)).toBeLessThan(0.5);
        expect(stands.distanceTo(rolled ?? stands)).toBeLessThan(0.5);
        [walker, rolled] = [now, stands];
      }
      expect(placeOf(builder).distanceTo(seat)).toBeLessThan(0.05);
      scene.dispose();
    });

    it("leaves a new desk for whoever comes to it, though the moment before knows of it already", () => {
      const scene = small();
      rebuild(scene);
      const extra = "c3";
      const papers = [...HELPED.papers, { ...paper(extra, 3), state: STATION_STATES.working }];
      const known: Stage = { ...HELPED, papers, actors: [...HELPED.actors, onBench(GPT.id)], desks: [...HELPED.desks, desk(extra, 3)] };
      scene.show(known, true);
      scene.show({ ...known, papers: papers.map((each) => (each.itemId === extra ? { ...each, holders: [GPT.id] } : each)), actors: [...HELPED.actors, { ...builds(GPT.id), workerId: `builder-${extra}`, seat: chair(extra), papers: [extra] }] }, true);
      nextFrame();
      nextFrame();
      const seen = () => meshesWith((pick) => pick.kind === "station" && pick.itemId === extra).some((mesh) => mesh.name === "screen" && isSeen(mesh));
      expect(seen()).toBe(false);
      for (let frame = 0; frame < 600 && scene.busy; frame += 1) nextFrame();
      expect(seen()).toBe(true);
      scene.dispose();
    });

    it.each([["a seek", false, false], ["less motion", true, true]])("puts everyone in place at once for %s", (_, acted, reducedMotion) => {
      const seat = jumpedTo();
      const scene = small(reducedMotion);
      rebuild(scene);
      scene.show(HELPED, acted);
      nextFrame();
      expect(placeOf(builder).distanceTo(seat)).toBeLessThan(0.05);
      expect(scene.figureOf(builder)).toBeDefined();
      scene.dispose();
    });

    it("puts everyone in place at once for a seek while a desk still rolls", () => {
      const seat = jumpedTo();
      const scene = small();
      rebuild(scene);
      scene.show(HELPED, true);
      nextFrame();
      scene.show(HELPED, false);
      nextFrame();
      expect(placeOf(builder).distanceTo(seat)).toBeLessThan(0.05);
      expect(scene.busy).toBe(false);
      scene.dispose();
    });
  });

  it("holds a directed figure as it was told through the frames, and gives it back", () => {
    const { scene } = open();
    build(scene);
    scene.show(HELPED, false);
    const figure = scene.figureOf(`builder-${ITEM}`);
    if (figure === undefined) throw new Error("nobody sits there");
    const prop = new Object3D();
    const height = () => figure.hands[1].getWorldPosition(new Vector3()).y;
    nextFrame();
    const resting = height();
    figure.pose({ arms: [{ raise: 0, out: 0 }, { raise: -Math.PI, out: 0 }], lean: 0 });
    figure.hold(prop);
    nextFrame();
    nextFrame();
    expect(height()).toBeGreaterThan(resting);
    // Upright in a raised hand.
    expect(new Vector3(0, 1, 0).transformDirection(prop.matrixWorld).y).toBeGreaterThan(0.9);
    figure.pose(null);
    figure.hold(null);
    for (let frame = 0; frame < 60; frame += 1) nextFrame();
    expect(prop.parent).toBeNull();
    expect(Math.abs(height() - resting)).toBeLessThan(0.2);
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
