import { AVAILABILITY } from "@contracts/timeline";
import { Mesh, MeshBasicMaterial, MeshStandardMaterial, type Object3D, Sprite, SpriteMaterial, TubeGeometry, type Vector3 } from "three";
import { describe, expect, it } from "vitest";
import { MINUTE_MS, SECOND_MS } from "@core/time";
import { EnergyStation } from "./energy";
import { type Box, routeBetween, type Spot } from "./energy-route";
import { accentOf } from "@shared/agents/host-look";
import { type EnergyConnection, type EnergyDispenser, type EnergyInput, energyState, type EnergyWindow } from "./energy-state";
import type { EnergyWords } from "./energy-words";

const START = Date.parse("2026-12-01T20:00:00Z");
/** Long enough after a reading for its level to have settled. */
const LATER = START + 10 * MINUTE_MS;
const RESET = START + 60 * MINUTE_MS;

const WORDS: EnergyWords = { remaining: String, unknown: "unknown", stale: "stale", limited: "limited", resetsIn: String, resetClock: String, resetDue: "due" };

const limitOf = (more: Partial<EnergyWindow> = {}): EnergyWindow => ({ id: "5h", label: "5 hours", remaining: 60, previous: 80, measuredAt: START, resetsAt: RESET, availability: AVAILABILITY.available, availableSince: START, stale: false, ...more });
const dispenser = (id: string, provider: string, ...windows: readonly EnergyWindow[]): EnergyDispenser => ({ id, provider, label: id, mark: id.slice(0, 2), windows });
const connection = (seatId: string, dispenserId: string | null, x: number, more: Partial<EnergyConnection> = {}): EnergyConnection => ({ seatId, dispenserId, seat: { x, z: 4 }, working: true, waitsSince: null, ...more });

const LAYOUT: EnergyInput["layout"] = { station: { x: -5, z: -3 }, bounds: { minX: -8, maxX: 8, minZ: -5, maxZ: 7 }, obstacles: [{ minX: -3, maxX: 3, minZ: 1, maxZ: 2 }] };
const CLAUDE = dispenser("c1", "claude", limitOf());
const input = (more: Partial<EnergyInput> = {}): EnergyInput => ({ clock: { time: LATER, pace: 1 }, dispensers: [CLAUDE], connections: [connection("a", "c1", 0)], layout: LAYOUT, reducedMotion: false, ...more });
const atTime = (time: number): Pick<EnergyInput, "clock"> => ({ clock: { time, pace: 1 } });

const levelOf = (given: EnergyInput): number | null | undefined => energyState(given).dispensers[0]?.gauges[0]?.level;
const cupOf = (given: EnergyInput): number | undefined => energyState(given).connections[0]?.cup;

describe("the state of the energy station", () => {
  it("moves a level from one reading to the next and stays at the last", () => {
    const during = levelOf(input(atTime(START + 5 * SECOND_MS))) ?? 0;
    expect(levelOf(input(atTime(START)))).toBeCloseTo(0.8);
    expect(during).toBeGreaterThan(0.6);
    expect(during).toBeLessThan(0.8);
    expect(levelOf(input())).toBeCloseTo(0.6);
    expect(energyState(input(atTime(START))).dispensers[0]?.gauges[0]?.remaining).toBe(60);
  });

  it("invents no level for a window that reports none, before or after a known one", () => {
    expect(levelOf(input({ dispensers: [dispenser("c1", "claude", limitOf({ remaining: null }))] }))).toBeNull();
    expect(levelOf(input({ ...atTime(START), dispensers: [dispenser("c1", "claude", limitOf({ previous: null }))] }))).toBeCloseTo(0.6);
  });

  it("refills nothing and starts nothing when the countdown reaches zero", () => {
    const spent = dispenser("c1", "claude", limitOf({ remaining: 0, previous: 5, availability: AVAILABILITY.limited }));
    const state = energyState(input({ ...atTime(RESET + MINUTE_MS), dispensers: [spent], connections: [connection("a", "c1", 0, { working: false, waitsSince: START })] }));
    expect(state.dispensers[0]?.gauges[0]).toMatchObject({ level: 0, resetsIn: 0 });
    expect(state.connections[0]).toMatchObject({ cup: 0, flowing: false });
  });

  it("refills the cup on a reading made after the wait began, and flows only once the agent works", () => {
    const waiting = [connection("a", "c1", 0, { working: false, waitsSince: START })];
    const before = dispenser("c1", "claude", limitOf({ measuredAt: START - MINUTE_MS, availableSince: START - MINUTE_MS }));
    const fresh = limitOf({ remaining: 100, previous: 0, measuredAt: RESET, availableSince: RESET });
    const at = atTime(RESET + MINUTE_MS);
    expect(cupOf(input({ ...at, dispensers: [before], connections: waiting }))).toBe(0);
    expect(cupOf(input({ ...at, dispensers: [dispenser("c1", "claude", fresh, limitOf({ id: "week", availability: AVAILABILITY.limited }))], connections: waiting }))).toBe(0);
    expect(energyState(input({ ...at, dispensers: [dispenser("c1", "claude", fresh)], connections: waiting })).connections[0]).toMatchObject({ cup: 1, flowing: false });
  });

  it("keeps an agent on another allowance of the same host working through a limit", () => {
    const state = energyState(input({
      dispensers: [dispenser("c1", "claude", limitOf({ remaining: 0, availability: AVAILABILITY.limited })), dispenser("c2", "claude", limitOf())],
      connections: [connection("a", "c1", -2, { working: false, waitsSince: START }), connection("b", "c2", 2)],
    }));
    expect(state.connections).toMatchObject([{ seatId: "a", cup: 0, flowing: false }, { seatId: "b", cup: 1, flowing: true }]);
  });

  it("gives a provider it does not know the same colour each time, and none of the known ones", () => {
    expect(accentOf("newcomer")).toBe(accentOf("newcomer"));
    expect(new Set(["claude", "codex", "cursor", "antigravity", "newcomer", "another"].map(accentOf)).size).toBe(6);
  });

  it("shows every state at its end where motion is reduced", () => {
    const still = energyState(input({ ...atTime(START), reducedMotion: true }));
    expect(still.dispensers[0]?.gauges[0]?.level).toBeCloseTo(0.6);
    expect(still.connections[0]).toMatchObject({ flowing: true, phase: 0 });
  });
});

describe("a tube's way", () => {
  const bounds: Box = { minX: -10, maxX: 10, minZ: -10, maxZ: 10 };
  const enters = (way: readonly Spot[], box: Box): boolean =>
    way.slice(1).some((to, index) => {
      const from = way[index] ?? to;
      return Math.max(from.x, to.x) > box.minX && Math.min(from.x, to.x) < box.maxX && Math.max(from.z, to.z) > box.minZ && Math.min(from.z, to.z) < box.maxZ;
    });

  it("goes around the furniture in every lane, inside the room", () => {
    const desks: Box[] = [{ minX: -2, maxX: 2, minZ: -1, maxZ: 1 }, { minX: 2.3, maxX: 5, minZ: -1, maxZ: 1 }];
    for (let lane = 0; lane < 12; lane += 1) {
      const way = routeBetween({ x: 0, z: -4 }, { x: 0.5, z: 1.1 }, desks, bounds, lane);
      expect(way[0]).toEqual({ x: 0, z: -4 });
      expect(way.at(-1)).toEqual({ x: 0.5, z: 1.1 });
      expect(desks.some((desk) => enters(way, desk))).toBe(false);
    }
  });

  it("still reaches a seat that is walled off", () => {
    const wall: Box = { minX: -10, maxX: 10, minZ: -1, maxZ: 1 };
    expect(routeBetween({ x: 0, z: -4 }, { x: 3, z: 4 }, [wall], bounds, 0).at(-1)).toEqual({ x: 3, z: 4 });
  });
});

const isMesh = (node: Object3D): node is Mesh => node instanceof Mesh;
const part = (root: Object3D, ...names: readonly string[]): Object3D => {
  let found = root;
  for (const name of names) {
    const next = found.getObjectByName(name);
    if (next === undefined) throw new Error(`no ${name} in ${found.name}`);
    found = next;
  }
  return found;
};
/** The light in a seat's tube: whether it shows, how far it has run, and where the tube begins. */
const flowOf = (station: EnergyStation, seatId: string): { readonly visible: boolean; readonly run: number | undefined; readonly startsAt: number; readonly way: readonly Vector3[] } => {
  const flow = part(station.group, `connection:${seatId}`, "flow");
  if (!isMesh(flow) || !(flow.material instanceof MeshBasicMaterial) || !(flow.geometry instanceof TubeGeometry)) throw new Error("the flow is no lit tube");
  return { visible: flow.visible, run: flow.material.map?.offset.x, startsAt: flow.geometry.parameters.path.getPoint(0).x, way: flow.geometry.parameters.path.getSpacedPoints(200) };
};
const drawn = (given: EnergyInput): EnergyStation => {
  const station = new EnergyStation();
  station.update(given, WORDS);
  return station;
};
/** Everything a viewer would see differ: what is shown, where, and how large. */
const picture = (station: EnergyStation): unknown[] => {
  const seen: unknown[] = [];
  station.group.traverse((node) => seen.push([node.name, node.visible, node.position.toArray(), node.scale.toArray()]));
  return seen;
};

describe("the energy station", () => {
  it("draws each window on its own, with liquid only where the level is known", () => {
    const { group } = drawn(input({ dispensers: [dispenser("c1", "claude", limitOf(), limitOf({ id: "week", remaining: null }))] }));
    expect(part(group, "gauge:5h", "liquid")).toMatchObject({ visible: true });
    expect(part(group, "gauge:5h", "liquid").scale.y).toBeCloseTo(0.6);
    expect(part(group, "gauge:5h", "unmeasured").visible).toBe(false);
    expect(part(group, "gauge:week", "liquid").visible).toBe(false);
    expect(part(group, "gauge:week", "unmeasured").visible).toBe(true);
  });

  it("moves light through the tube of an agent at work and through no other", () => {
    const station = new EnergyStation();
    const connections = [connection("a", "c1", -2), connection("b", "c1", 2, { working: false })];
    station.update(input({ connections }), WORDS);
    const before = flowOf(station, "a").run;
    station.update(input({ ...atTime(LATER + 100), connections }), WORDS);
    expect(flowOf(station, "a").visible).toBe(true);
    expect(flowOf(station, "a").run).not.toBe(before);
    expect(flowOf(station, "b").visible).toBe(false);
  });

  it("shows a stale level apart from a current one", () => {
    const material = (stale: boolean) => {
      const liquid = part(drawn(input({ dispensers: [dispenser("c1", "claude", limitOf({ stale }))] })).group, "liquid");
      if (!isMesh(liquid) || !(liquid.material instanceof MeshStandardMaterial)) throw new Error("no liquid");
      return liquid.material;
    };
    expect(material(true).color.getHex()).not.toBe(material(false).color.getHex());
  });

  it("leads the tube to the other dispenser when the agent falls back", () => {
    const station = new EnergyStation();
    const dispensers = [CLAUDE, dispenser("x1", "codex", limitOf())];
    station.update(input({ dispensers }), WORDS);
    const before = part(station.group, "connection:a");
    station.update(input({ dispensers, connections: [connection("a", "x1", 0)] }), WORDS);
    const { startsAt } = flowOf(station, "a");
    const place = (id: string): number => Math.abs(part(station.group, `dispenser:${id}`).position.x - startsAt);
    expect(before.parent).toBeNull();
    expect(place("x1")).toBeLessThan(place("c1"));
  });

  it("leads a tube past the seats of others, on a line of its own", () => {
    const behind = { ...connection("b", "c1", 0), seat: { x: 0, z: 6 } };
    const station = drawn(input({ connections: [connection("a", "c1", 0), behind] }));
    const [near, far] = [flowOf(station, "a").way, flowOf(station, "b").way];
    const gap = (from: readonly Spot[], to: Spot): number => Math.min(...from.map(({ x, z }) => Math.hypot(x - to.x, z - to.z)));
    expect(gap(far, { x: 0, z: 4 })).toBeGreaterThan(0.25);
    expect(gap(far, near.at(-1) ?? { x: 0, z: 4 })).toBeGreaterThan(0.1);
  });

  it("draws the same at an instant however it got there", () => {
    const wandered = new EnergyStation();
    const instant = input(atTime(START + 5 * SECOND_MS));
    wandered.update(input({ dispensers: [CLAUDE, dispenser("x1", "codex", limitOf())], connections: [connection("b", "x1", 2)] }), WORDS);
    wandered.update(instant, WORDS);
    expect(picture(wandered)).toEqual(picture(drawn(instant)));
  });

  it("keeps its meshes from frame to frame", () => {
    const station = drawn(input());
    const [cabinet, tube] = [part(station.group, "dispenser:c1"), part(station.group, "connection:a")];
    station.update(input(atTime(LATER + 100)), WORDS);
    expect(part(station.group, "dispenser:c1")).toBe(cabinet);
    expect(part(station.group, "connection:a")).toBe(tube);
  });

  it("stands a cup of its own at a seat whose source is not known, with no tube to it, until the source is", () => {
    const station = drawn(input({ connections: [connection("a", null, 0), connection("b", "gone", 2)] }));
    const [a, b] = ["unread:a", "unread:b"].map((name) => part(station.group, name).position);
    expect(a?.distanceTo(b ?? a)).toBeGreaterThan(1);
    expect([station.group.getObjectByName("connection:a"), station.group.getObjectByName("connection:b")]).toEqual([undefined, undefined]);
    station.update(input({ connections: [connection("a", "c1", 0)] }), WORDS);
    expect(station.group.getObjectByName("unread:a")).toBeUndefined();
    expect(flowOf(station, "a").visible).toBe(true);
  });

  it("frees everything it made", () => {
    const station = drawn(input({ connections: [connection("a", "c1", 0), connection("b", null, 2)] }));
    const held = new Set<{ addEventListener: (type: "dispose", listener: () => void) => void }>();
    station.group.traverse((node) => {
      if (isMesh(node)) held.add(node.geometry);
      if (!isMesh(node) && !(node instanceof Sprite)) return;
      for (const material of [node.material].flat()) {
        held.add(material);
        if ((material instanceof MeshBasicMaterial || material instanceof MeshStandardMaterial || material instanceof SpriteMaterial) && material.map !== null) held.add(material.map);
      }
    });
    let freed = 0;
    for (const one of held) one.addEventListener("dispose", () => { freed += 1; });
    station.dispose();
    expect(held.size).toBeGreaterThan(0);
    expect(freed).toBe(held.size);
    expect(station.group.children).toHaveLength(0);
  });
});
