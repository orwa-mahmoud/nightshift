import type * as Three from "three";
import { Mesh, type Object3D, type Scene, Sprite, Vector3 } from "three";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { activityOf } from "./activity";
import { TOLD_EVENTS, TOLD_ITEMS, TOLD_RECORDS, TOLD_SEATS, toldAt } from "./activity.fixture";
import { castOf } from "./cast";
import { type FloorPalette, FloorScene } from "./floor-scene";
import { floorAt } from "./replay";
import type { Box } from "./scene/energy-route";
import type { SceneWords } from "./scene/shows";
import { RUN_ON_MS, untilNext } from "./scene/timing";
import { stageAt } from "./stage";

const drawn: { scene: Scene | null; frames: number } = { scene: null, frames: 0 };

// jsdom has no WebGL: only the renderer is replaced, and it keeps what it was asked to draw.
vi.mock("three", async (importOriginal) => {
  const three = await importOriginal<typeof Three>();
  class Renderer {
    readonly domElement = document.createElement("canvas");
    readonly shadowMap = {};
    readonly setPixelRatio = (): void => undefined;
    readonly setSize = (): void => undefined;
    render(scene: Scene): void {
      scene.updateMatrixWorld(true);
      drawn.scene = scene;
      drawn.frames += 1;
    }
    readonly dispose = (): void => undefined;
  }
  return { ...three, WebGLRenderer: Renderer };
});

const PALETTE: FloorPalette = { station: { waiting: "#202020", blocked: "#212121", working: "#303030", review: "#313131", done: "#404040", stopped: "#505050" }, paused: "#808080", decision: "#909090", failed: "#c00000" };
const WORDS: SceneWords = { energy: { remaining: String, unknown: "unknown", stale: "stale", limited: "limited", resetsIn: String, resetClock: String, resetDue: "due" }, say: ({ fact }) => fact, judge: String, ballot: String, allowance: (host) => host, window: (_, window) => window };
const FRAME_MS = 50;
const RECORDED = [...TOLD_EVENTS, ...TOLD_RECORDS];
const TIMES = [...new Set(RECORDED.map((each) => Date.parse(each.at)))].sort((left, right) => left - right);
const CAST = castOf(TOLD_EVENTS, TOLD_SEATS, { host: "claude", connection: null, model: "claude-opus-5-5" });
const ACTIVITY = activityOf(TOLD_EVENTS, TOLD_RECORDS);
const stageOf = (at: number) => stageAt(floorAt(TOLD_ITEMS, TOLD_EVENTS, at), CAST, at);

describe("the scenes at the desks", () => {
  let container: HTMLElement;
  let frames: FrameRequestCallback[];
  let hidden = false;
  let now = 0;
  const opened: FloorScene[] = [];

  const open = (reducedMotion = false): FloorScene => {
    const scene = new FloorScene(container, PALETTE, reducedMotion, () => undefined);
    scene.follow(ACTIVITY, WORDS);
    scene.build(stageOf(toldAt("20:00")).papers, CAST, (figure) => figure.name ?? "");
    opened.push(scene);
    return scene;
  };
  const nextFrame = (count = 1): void => {
    for (let frame = 0; frame < count; frame += 1) {
      now += FRAME_MS;
      for (const callback of frames.splice(0)) callback(now);
    }
  };
  /** Stands the floor at a time: by a jump, or acted out from where it is. */
  const stand = (scene: FloorScene, time: string, acted = false): void => {
    const at = toldAt(time);
    scene.show(stageOf(at), acted);
    scene.timing = { kind: "stands", at, until: untilNext(TIMES, at) };
    nextFrame();
  };
  /** Until everyone sits and whatever the moment began has settled. */
  const settle = (scene: FloorScene): void => {
    for (let frame = 0; frame < 2400 && (scene.busy || !scene.clock.still); frame += 1) nextFrame();
    nextFrame(30);
  };

  const find = (name: string): Object3D => {
    const found = drawn.scene?.getObjectByName(name);
    if (found === undefined) throw new Error(`no ${name} is drawn`);
    return found;
  };
  const isSeen = (node: Object3D | null): boolean => node === null || (node.visible && isSeen(node.parent));
  const seen = (name: string): number => {
    let count = 0;
    drawn.scene?.traverse((node) => { if (node.name === name && isSeen(node)) count += 1; });
    return count;
  };
  const inHandsOf = (name: string): string | undefined => {
    for (let node: Object3D | null = find(name); node !== null; node = node.parent) {
      const { pick } = node.userData as { pick?: { workerId?: string } };
      if (pick?.workerId !== undefined) return pick.workerId;
    }
    return undefined;
  };

  beforeEach(() => {
    container = document.createElement("div");
    document.body.appendChild(container);
    frames = [];
    hidden = false;
    now = 0;
    vi.spyOn(performance, "now").mockImplementation(() => now);
    vi.spyOn(document, "hidden", "get").mockImplementation(() => hidden);
    vi.stubGlobal("requestAnimationFrame", (callback: FrameRequestCallback) => frames.push(callback));
    vi.stubGlobal("cancelAnimationFrame", () => { frames = []; });
    vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue(null);
  });

  afterEach(() => {
    for (const scene of opened.splice(0)) scene.dispose();
    container.remove();
    drawn.scene = null;
    drawn.frames = 0;
    vi.unstubAllGlobals();
    vi.restoreAllMocks();
  });

  it("puts one paper on the desk under review, and in the hand of whoever has it", () => {
    const scene = open();
    stand(scene, "20:05");
    const [before, sheets] = [seen("review-paper"), seen("item-paper")];
    expect(before).toBe(0);
    stand(scene, "20:12");
    expect([seen("review-paper"), seen("item-paper")]).toEqual([1, sheets - 1]);
    expect(inHandsOf("review-glasses")).toBe("reviewer-a1aa");
    stand(scene, "20:15");
    expect(inHandsOf("review-paper")).toBe("builder-a1aa");
    stand(scene, "20:05");
    expect([seen("review-paper"), seen("item-paper")]).toEqual([0, sheets]);
  });

  it("goes on with a review once its desk has rolled to its place in a room built again", () => {
    const scene = open();
    stand(scene, "20:12");
    expect(seen("review-paper")).toBe(1);
    const larger = { ...CAST, figures: [...CAST.figures, ...CAST.figures.map((figure) => ({ ...figure, id: `${figure.id}-more` }))], seating: { ...CAST.seating, places: [...CAST.seating.places, ...CAST.seating.places] } };
    scene.build(stageOf(toldAt("20:12")).papers, larger, (figure) => figure.name ?? "");
    stand(scene, "20:12", true);
    expect(seen("review-paper")).toBe(0);
    settle(scene);
    expect(seen("review-paper")).toBe(1);
  });

  it("judges at the item's own desk, cleared for it, and puts the screens back on the way back", () => {
    const scene = open();
    stand(scene, "20:30");
    const screens = seen("screen");
    const desks = scene.plan?.desks.length;
    stand(scene, "20:38");
    expect(seen("table")).toBe(0);
    expect(scene.plan?.desks).toHaveLength(desks ?? 0);
    expect(seen("screen")).toBe(screens - 3);
    expect([1, 2, 3].map((candidate) => find(`paper:${String(candidate)}`).position.y < 1)).toEqual([true, true, true]);
    expect(inHandsOf("paddle:1")).toBe("judge2-b2bb");
    stand(scene, "20:41");
    expect(inHandsOf("trophy:2")).toBe("builder2-b2bb");
    stand(scene, "20:30");
    expect(seen("screen")).toBe(screens);
    expect([drawn.scene?.getObjectByName("trophy:2"), drawn.scene?.getObjectByName("paper:1")]).toEqual([undefined, undefined]);
  });

  it("lays each candidate's paper at its own Builder's workplace, with nothing over another", () => {
    const scene = open();
    stand(scene, "20:38");
    const places = [1, 2, 3].map((candidate) => {
      const builder = scene.plan?.desks.flatMap((desk) => desk.seats).find((seat) => seat.agentId === `builder${String(candidate)}-b2bb`);
      const paper = find(`paper:${String(candidate)}`).getWorldPosition(new Vector3());
      expect(Math.abs(paper.x - (builder?.at.x ?? NaN))).toBeLessThan(0.5);
      return paper;
    });
    expect(places[0]?.distanceTo(places[1] ?? new Vector3()) ?? 0).toBeGreaterThan(0.5);
  });

  it("stops the flow and the agent at a limit, keeps the others going, and starts again only on the revival", () => {
    const scene = open();
    const flows = (item: string): boolean => find("energy").children.filter((part) => part.name.startsWith(`connection:${item}/`)).some((part) => part.getObjectByName("flow")?.visible === true);
    const full = (item: string): boolean => find("energy").children.filter((part) => part.name.startsWith(`connection:${item}/`)).some((part) => part.getObjectByName("drink")?.visible === true);
    stand(scene, "20:39");
    expect([flows("a1aa"), flows("c3cc")]).toEqual([true, true]);
    stand(scene, "20:41");
    expect([flows("a1aa"), flows("c3cc"), full("c3cc")]).toEqual([true, false, false]);
    stand(scene, "20:54");
    expect([flows("c3cc"), full("c3cc")]).toEqual([false, true]);
    stand(scene, "20:56");
    expect(flows("c3cc")).toBe(true);
  });

  it("stands the dispensers clear of everything else along the wall, inside the room", () => {
    const scene = open();
    stand(scene, "20:20");
    const { bounds, obstacles } = scene.plan ?? { bounds: { minX: 0, maxX: 0, minZ: 0, maxZ: 0 }, obstacles: [] };
    const cabinets = find("energy").children.filter((part) => part.name.startsWith("dispenser:")).map((part) => part.position);
    expect(cabinets).toHaveLength(2);
    const holds = (box: Box, { x, z }: Vector3) => x > box.minX && x < box.maxX && z > box.minZ && z < box.maxZ;
    for (const place of cabinets) {
      expect(holds(bounds, place)).toBe(true);
      expect(obstacles.some((box) => holds(box, place))).toBe(false);
    }
  });

  it("has the Reviewer walk in before the review begins, and everyone end where a jump shows them", () => {
    const scene = open();
    stand(scene, "20:10");
    stand(scene, "20:11", true);
    nextFrame(4);
    expect([scene.busy, drawn.scene?.getObjectByName("review-glasses")]).toEqual([true, undefined]);
    settle(scene);
    expect(inHandsOf("review-glasses")).toBe("reviewer-a1aa");
  });

  it("acts the last moment out to its end, then shows what a jump to it shows", () => {
    const pictureOf = (): string[] => {
      const parts: string[] = [];
      drawn.scene?.traverse((node) => {
        if (/^(review-|paper:|paddle:|trophy|board|notes)/.test(node.name) && isSeen(node)) parts.push(`${node.name} ${node.getWorldPosition(new Vector3()).toArray().map((value) => value.toFixed(1)).join(" ")}`);
      });
      return parts.sort();
    };
    const jumped = open(true);
    const states = ["20:14", "20:15", "20:25", "20:31", "20:38", "20:41"].map((time) => {
      stand(jumped, time);
      return pictureOf();
    });
    jumped.dispose();
    opened.length = 0;
    const played = open();
    stand(played, "20:13");
    ["20:14", "20:15", "20:25", "20:31", "20:38", "20:41"].forEach((time, index) => {
      stand(played, time, true);
      expect(played.clock.still).toBe(false);
      settle(played);
      expect(played.clock.at).toBe(toldAt(time) + RUN_ON_MS);
      expect(pictureOf()).toEqual(states[index]);
    });
  });

  it("draws nothing while the page is hidden, and goes on when it is seen again", () => {
    const scene = open();
    stand(scene, "20:12");
    hidden = true;
    document.dispatchEvent(new Event("visibilitychange"));
    const before = drawn.frames;
    nextFrame(5);
    expect(drawn.frames).toBe(before);
    hidden = false;
    document.dispatchEvent(new Event("visibilitychange"));
    nextFrame(3);
    expect(drawn.frames).toBeGreaterThan(before + 2);
  });

  it("frees everything it made on leaving, whatever was in hands by then", () => {
    const held = new Set<{ addEventListener: (type: "dispose", listener: () => void) => void }>();
    const freed = new Set<unknown>();
    const watch = (): void => {
      drawn.scene?.traverse((node) => {
        if (!(node instanceof Mesh) && !(node instanceof Sprite)) return;
        const { geometry, material } = node as Mesh;
        for (const part of [...(node instanceof Mesh ? [geometry] : []), ...[material].flat()]) {
          if (held.has(part)) continue;
          held.add(part);
          part.addEventListener("dispose", () => { freed.add(part); });
        }
      });
    };
    const scene = open();
    for (const time of ["20:05", "20:12", "20:14", "20:15", "20:25", "20:32", "20:38", "20:41", "20:15", "20:38"]) {
      stand(scene, time);
      watch();
    }
    scene.dispose();
    opened.length = 0;
    expect(held.size).toBeGreaterThan(100);
    expect([...held].filter((part) => !freed.has(part))).toHaveLength(0);
    nextFrame(2);
    expect(frames).toHaveLength(0);
  });
});
