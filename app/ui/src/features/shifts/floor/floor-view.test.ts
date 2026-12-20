import type * as Three from "three";
import { Box3, type Camera, type Object3D, Raycaster, type Scene, Sprite, Vector3 } from "three";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { activityOf } from "./activity";
import { crowdOf, TOLD_ITEMS, toldAt } from "./activity.fixture";
import { castOf } from "./cast";
import { type FloorPalette, FloorScene } from "./floor-scene";
import { floorAt } from "./replay";
import type { SceneWords } from "./scene/shows";
import { stageAt } from "./stage";

const drawn: { scene: Scene | null; camera: Camera | null } = { scene: null, camera: null };

// jsdom has no WebGL: only the renderer is replaced, and it keeps what it was asked to draw and from where.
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
      Object.assign(drawn, { scene, camera });
    }
    readonly dispose = (): void => undefined;
  }
  return { ...three, WebGLRenderer: Renderer };
});

const PALETTE: FloorPalette = { station: { waiting: "#202020", blocked: "#212121", working: "#303030", review: "#313131", done: "#404040", stopped: "#505050" }, paused: "#808080", decision: "#909090", failed: "#c00000" };
const WORDS: SceneWords = { energy: { remaining: String, unknown: "unknown", stale: "stale", limited: "limited", resetsIn: String, resetClock: String, resetDue: "due" }, say: ({ fact }) => fact, judge: String, ballot: String, allowance: (host) => host, window: (_, window) => window };
/** A floor as wide as a laptop shows it, and one nearly square. */
const VIEWS = [{ width: 1122, height: 558 }, { width: 620, height: 520 }];
const CROWDS = [1, 3, 8].flatMap((agents) => [1, 2, 3, 4].map((allowances) => ({ agents, allowances })));

describe("what the floor shows from where its camera first stands", () => {
  let container: HTMLElement;
  const opened: FloorScene[] = [];

  const look = (agents: number, allowances: number, { width, height }: { readonly width: number; readonly height: number }): { readonly scene: Scene; readonly camera: Camera } => {
    const { events, seats, records } = crowdOf(agents, allowances);
    Object.defineProperties(container, { clientWidth: { value: width, configurable: true }, clientHeight: { value: height, configurable: true } });
    const cast = castOf(events, seats.map((seat) => ({ ...seat, character: null })), { host: "claude", model: "claude-opus-5-5" });
    const at = toldAt("20:40");
    const stage = stageAt(floorAt(TOLD_ITEMS, events, at), cast, at);
    const floor = new FloorScene(container, PALETTE, true, () => undefined);
    opened.push(floor);
    floor.follow(activityOf(events, records, seats), WORDS);
    floor.build(stage.papers, cast, (figure) => figure.name ?? "");
    floor.show(stage, false);
    floor.timing = { kind: "stands", at, until: Infinity };
    for (const frame of frames.splice(0)) frame(1);
    if (drawn.scene === null || drawn.camera === null) throw new Error("nothing was drawn");
    return { scene: drawn.scene, camera: drawn.camera };
  };
  let frames: FrameRequestCallback[];
  const named = (root: Object3D, prefix: string): readonly Object3D[] => {
    const found: Object3D[] = [];
    root.traverse((node) => { if (node.name.startsWith(prefix)) found.push(node); });
    return found;
  };
  const isIn = (node: Object3D | null, root: Object3D): boolean => node !== null && (node === root || isIn(node.parent, root));
  const isSeen = (node: Object3D | null): boolean => node === null || (node.visible && isSeen(node.parent));

  beforeEach(() => {
    container = document.createElement("div");
    document.body.appendChild(container);
    frames = [];
    vi.stubGlobal("requestAnimationFrame", (callback: FrameRequestCallback) => frames.push(callback));
    vi.stubGlobal("cancelAnimationFrame", () => { frames = []; });
    vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue(null);
  });
  afterEach(() => {
    for (const floor of opened.splice(0)) floor.dispose();
    container.remove();
    vi.unstubAllGlobals();
    vi.restoreAllMocks();
  });

  it.each(CROWDS)("has every level and readout in full view with $agents agents and $allowances allowances", ({ agents, allowances }) => {
    for (const view of VIEWS) {
      const { scene, camera } = look(agents, allowances, view);
      const dispensers = named(scene, "dispenser:");
      expect(dispensers).toHaveLength(Math.min(allowances, Math.max(1, agents - 1)));
      for (const dispenser of dispensers) {
        const parts = named(dispenser, "readout").concat(named(dispenser, "liquid"));
        expect(parts).toHaveLength(4);
        for (const part of parts) {
          const at = part.getWorldPosition(new Vector3());
          const seen = at.clone().project(camera);
          expect(Math.max(Math.abs(seen.x), Math.abs(seen.y))).toBeLessThan(1);
          const ray = new Raycaster();
          ray.camera = camera;
          ray.set(camera.position, at.clone().sub(camera.position).normalize());
          const before = ray.intersectObjects(scene.children, true).filter(({ object, distance }) => isSeen(object) && !isIn(object, dispenser) && distance < at.distanceTo(camera.position));
          expect(before.map(({ object }) => object.name)).toEqual([]);
        }
      }
    }
  });

  it.each(CROWDS)("writes no name over another with $agents agents and $allowances allowances", ({ agents, allowances }) => {
    const { scene, camera } = look(agents, allowances, VIEWS[0] ?? { width: 1, height: 1 });
    // The label on a tag's picture, as wide as the longest name of the crowd takes, without the empty edge around it.
    const LABEL = { across: 0.6, up: 0.875 };
    const boxes = named(scene, "name:").filter((tag): tag is Sprite => tag instanceof Sprite && isSeen(tag)).map((tag) => {
      const [middle, size] = [tag.getWorldPosition(new Vector3()).applyMatrix4(camera.matrixWorldInverse), tag.getWorldScale(new Vector3())];
      const across = (size.x * LABEL.across) / 2 / -middle.z;
      const up = (size.y * LABEL.up) / 2 / -middle.z;
      return { name: tag.name, left: middle.x / -middle.z - across, right: middle.x / -middle.z + across, low: middle.y / -middle.z - up, high: middle.y / -middle.z + up };
    });
    expect(boxes.length).toBeGreaterThanOrEqual((agents + 1) * 2);
    const covered = boxes.flatMap((one, index) => boxes.slice(index + 1).filter((other) => one.left < other.right && other.left < one.right && one.low < other.high && other.low < one.high).map((other) => `${one.name} and ${other.name}`));
    expect(covered).toEqual([]);
  });

  it.each(CROWDS.filter(({ agents }) => agents === 8))("keeps the board of a competition clear of the plan on the wall, with $allowances allowances", ({ allowances }) => {
    for (const view of VIEWS) {
      const { scene, camera } = look(8, allowances, view);
      const [board] = named(scene, "board");
      const [plan] = named(scene, "plan");
      if (board === undefined || plan === undefined) throw new Error("no board");
      const edges = (node: Object3D): readonly number[] => {
        const box = new Box3().setFromObject(node);
        return [box.min, box.max].flatMap(({ x }) => [box.min, box.max].flatMap(({ y }) => [box.min, box.max].map(({ z }) => new Vector3(x, y, z).project(camera).x)));
      };
      expect(Math.max(...edges(board))).toBeLessThan(Math.min(...edges(plan)));
    }
  });

  it("says at the seat of an agent whose allowance nobody knows that it is not known", () => {
    const { scene } = look(3, 2, VIEWS[0] ?? { width: 1, height: 1 });
    // The Coordinator and the last of the three; the others have a tube of their own.
    expect(named(scene, "unread:")).toHaveLength(2);
    expect(named(scene, "connection:")).toHaveLength(2);
  });
});
