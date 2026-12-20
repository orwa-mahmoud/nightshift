import { Group, Mesh, type Object3D, Scene, Vector3 } from "three";
import { afterEach, describe, expect, it } from "vitest";
import { BOARD, type CompetitionInput, CompetitionTable, type Cue } from "./competition";
import { after, competition, counted, GESTURE, MINUTE, PANEL, presented, revised, RUNOFF, verdict, voted } from "./competition.fixture";
import type { CompetitionClock, CompetitionRecord } from "./competition-state";

const DESK = { x: 4, z: -2 };
const inputOf = (record: CompetitionRecord, clock: CompetitionClock, more: Partial<CompetitionInput> = {}): CompetitionInput => ({
  desk: { ...DESK, width: 4 },
  papers: new Map(record.candidates.map(({ number }, index) => [number, { x: DESK.x + index - 1, z: DESK.z + 0.1 }])),
  builders: record.candidates.map(({ number }, index) => ({ agentId: `builder-${String(number)}`, candidate: number, seat: { x: DESK.x + index - 1, z: DESK.z + 1.2 } })),
  judges: record.judges.map((judge, index) => ({ agentId: `judge-${String(judge)}`, judge, seat: { x: DESK.x + index - 1, z: DESK.z - 1.2 }, expression: null })),
  record,
  clock,
  reducedMotion: false,
  ...more,
});

const tables: CompetitionTable[] = [];
afterEach(() => { for (const table of tables.splice(0)) table.dispose(); });

/** A room with a table in it, and figures that put what they are given in their hand. */
const room = () => {
  const scene = new Scene();
  const cues = new Map<string, Cue>();
  const hands = new Map<string, Group>();
  const figureOf = (agentId: string) => ({
    act: (cue: Cue | null): void => {
      const hand = hands.get(agentId) ?? new Group();
      hands.set(agentId, hand);
      scene.add(hand);
      if (cue === null) cues.delete(agentId);
      else cues.set(agentId, cue);
      hand.clear();
      if (cue !== null && cue.prop !== null) hand.add(cue.prop);
    },
  });
  const table = new CompetitionTable({ figureOf, words: { say: ({ fact }) => fact, judge: String, ballot: String } });
  tables.push(table);
  scene.add(table.group);
  /** Every named part of the room, those in hands included. */
  const parts = (prefix: string): string[] => {
    const found: string[] = [];
    scene.traverse((node) => { if (node.name.startsWith(prefix)) found.push(node.name); });
    return found;
  };
  const hand = (agentId: string): string | null => hands.get(agentId)?.children[0]?.name ?? null;
  const pose = (agentId: string) => cues.get(agentId)?.pose;
  return { scene, table, cues, hands, parts, hand, pose };
};

/** Where everything is, how it is turned and sized, and what everyone does. */
const pictureOf = ({ scene, cues }: ReturnType<typeof room>) => {
  scene.updateMatrixWorld(true);
  const places: unknown[] = [];
  scene.traverse((node) => { if (node.name !== "") places.push([node.name, node.matrixWorld.toArray()]); });
  return { places: places.map((place) => JSON.stringify(place)).sort(), cues: [...cues].map(([agentId, { pose, held, gaze, prop }]) => [agentId, pose, held, gaze?.toArray(), prop?.name]) };
};

const placeOf = (scene: Object3D, name: string): Vector3 => {
  scene.updateMatrixWorld(true);
  return scene.getObjectByName(name)?.getWorldPosition(new Vector3()) ?? new Vector3(NaN);
};

describe("the judging table", () => {
  it("has each Builder present its own paper in turn while the Judges take notes and show no vote", () => {
    const { scene, table, pose, hand, parts } = room();
    const during = (step: number) => ({ at: step * MINUTE + 3 * GESTURE, gesture: GESTURE });
    const distance = (candidate: number) => placeOf(scene, `paper:${String(candidate)}`).distanceTo(placeOf(scene, "board").setY(BOARD.middle));
    table.show(inputOf(PANEL, during(1)));
    expect([pose("builder-1"), pose("builder-2"), hand("judge-1")]).toEqual(["present", "wait", "notes"]);
    expect(distance(1)).toBeLessThan(0.2);
    table.show(inputOf(PANEL, during(2)));
    expect([pose("builder-1"), pose("builder-2")]).toEqual(["wait", "present"]);
    expect(distance(1)).toBeGreaterThan(1);
    expect(parts("paddle:")).toEqual([]);
  });

  it("raises a paddle for each vote of a panel, and gives the trophy only with the verdict", () => {
    const { table, hand, parts, pose } = room();
    table.show(inputOf(PANEL, after(6)));
    expect(["judge-1", "judge-2", "judge-3"].map(hand)).toEqual(["paddle:2", "paddle:1", "paddle:2"]);
    expect(parts("trophy")).toEqual([]);
    table.show(inputOf(PANEL, after(7)));
    expect(parts("trophy")).toEqual(["trophy:2"]);
    expect([hand("builder-2"), pose("builder-2"), pose("builder-1")]).toEqual(["trophy:2", "celebrate", "applaud"]);
  });

  it("shows the choice of a Judge who judges alone as one card, and rankings as cards in order", () => {
    const { table, hand } = room();
    table.show(inputOf(competition("majority", 2, 1, [presented(1), presented(2), voted(1, { choice: 2 }, 2)]), after(3)));
    expect(hand("judge-1")).toBe("card:2");
    table.show(inputOf(RUNOFF, after(9)));
    expect(hand("judge-5")).toBe("ranking:3,2,1");
  });

  it("gives the trophy to the owner's choice when the vote went to another candidate", () => {
    const { table, parts } = room();
    const outcome = counted({ finding: "won", winner: 2, authority: "owner", needed: 1 });
    const record = competition("majority", 2, 1, [presented(1), presented(2), voted(1, { choice: 2 }, 2), outcome, verdict({ by: "owner", winner: 1, parts: [] })]);
    table.show(inputOf(record, after(4)));
    expect(parts("trophy")).toEqual([]);
    table.show(inputOf(record, after(5)));
    expect(parts("trophy")).toEqual(["trophy:1"]);
  });

  it("shares one trophy on the table for a combined result, and has none when no candidate was chosen", () => {
    const { table, parts, pose } = room();
    const ending = (winner: number | null, others: readonly number[]) => competition("coordinator", 3, 2, [presented(1), presented(2), presented(3), verdict({ by: "coordinator", winner, parts: others })]);
    table.show(inputOf(ending(1, [3]), after(4)));
    expect(parts("trophy")).toEqual(["trophy:shared"]);
    expect([1, 2, 3].map((candidate) => pose(`builder-${String(candidate)}`))).toEqual(["celebrate", "applaud", "celebrate"]);
    table.show(inputOf(ending(null, []), after(4)));
    expect(parts("trophy")).toEqual([]);
    expect([1, 2, 3].map((candidate) => pose(`builder-${String(candidate)}`))).toEqual(["shrug", "shrug", "shrug"]);
  });

  it("lowers the paddles once the candidates change", () => {
    const { table, parts } = room();
    const record = competition("majority", 2, 2, [presented(1), presented(2), voted(1, { choice: 1 }, 2), voted(2, { choice: 1 }, 2), revised(2)]);
    table.show(inputOf(record, after(4)));
    expect(parts("paddle:")).toHaveLength(2);
    table.show(inputOf(record, after(5)));
    expect(parts("paddle:")).toEqual([]);
  });

  it("lets a character vary how a Judge looks, and never what it votes", () => {
    const { table, hand, pose } = room();
    const judged = (step: number) => {
      const input = inputOf(PANEL, after(step));
      table.show({ ...input, judges: input.judges.map((judge, index) => ({ ...judge, expression: (["inspector", "cheerful", null] as const)[index] ?? null })) });
    };
    judged(2);
    expect(["judge-1", "judge-2", "judge-3"].map(hand)).toEqual(["magnifier", null, null]);
    judged(6);
    expect(["judge-1", "judge-2", "judge-3"].map(hand)).toEqual(["paddle:2", "paddle:1", "paddle:2"]);
    judged(7);
    expect(["judge-1", "judge-2", "judge-3"].map(pose)).toEqual(["wait", "applaud", "wait"]);
  });

  it("gives the same picture of an instant however it was reached", () => {
    const [sought, fresh] = [room(), room()];
    const middle = { at: 2 * MINUTE + GESTURE / 2, gesture: GESTURE };
    for (const clock of [after(1), after(5), after(7), middle]) sought.table.show(inputOf(PANEL, clock));
    fresh.table.show(inputOf(PANEL, middle));
    expect(pictureOf(sought)).toEqual(pictureOf(fresh));
  });

  it("holds still within a state with reduced motion", () => {
    const here = room();
    const still = (time: number) => {
      here.table.show(inputOf(PANEL, { at: time, gesture: GESTURE }, { reducedMotion: true }));
      return pictureOf(here);
    };
    const start = still(MINUTE);
    expect(still(MINUTE + GESTURE / 2)).toEqual(start);
    expect(still(7 * MINUTE + 1)).toEqual(still(9 * MINUTE));
  });

  it("seats five agents, keeps the figures of those who leave, and empties their hands", () => {
    const { table, cues, hand } = room();
    const five = competition("majority", 3, 2, [presented(1), presented(2), presented(3), voted(1, { choice: 2 }, 3), voted(2, { choice: 2 }, 3)]);
    const input = inputOf(five, after(5));
    table.show(input);
    expect(cues.size).toBe(5);
    expect(hand("judge-2")).toBe("paddle:2");
    table.show({ ...input, judges: input.judges.slice(0, 1) });
    expect([hand("judge-1"), hand("judge-2")]).toEqual(["paddle:2", null]);
  });

  it("frees every mesh it made, through every state and once it is gone", () => {
    const { scene, table, hands } = room();
    const alive = new Set<unknown>();
    const watched = new Set<unknown>();
    const watch = (): void => {
      scene.traverse((node) => {
        if (!(node instanceof Mesh)) return;
        const { geometry, material } = node as Mesh;
        for (const part of [geometry, ...(Array.isArray(material) ? material : [material])]) {
          if (watched.has(part)) continue;
          watched.add(part);
          alive.add(part);
          part.addEventListener("dispose", () => { alive.delete(part); });
        }
      });
    };
    const combined = competition("majority", 2, 3, [presented(1), presented(2), verdict({ by: "coordinator", winner: 1, parts: [2] })]);
    for (const step of [1, 3, 6, 7]) {
      table.show(inputOf(PANEL, after(step)));
      watch();
    }
    table.show(inputOf(combined, after(3)));
    watch();
    expect(alive.size).toBeGreaterThan(0);
    table.dispose();
    expect(alive.size).toBe(0);
    expect(scene.children.filter((child) => ![...hands.values()].some((hand) => hand === child))).toEqual([]);
    expect([...hands.values()].every((hand) => hand.children.length === 0)).toBe(true);
  });
});
