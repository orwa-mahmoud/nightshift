import { Box3, Matrix4, Mesh, type Object3D, Scene, Vector3 } from "three";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { Crew } from "./crew";
import { POSES } from "./poses";
import { Robot } from "./robot";
import { discard } from "./shapes";

const FRAME = 1 / 15;
const DOOR = new Vector3(8, 0, -3);
/** To a seat straight ahead, round one corner, and round several with a way back. */
const WAYS = {
  straight: [DOOR, new Vector3(-2, 0, -3)],
  "round a corner": [DOOR, new Vector3(6, 0, -3), new Vector3(6, 0, 2), new Vector3(5, 0, 2), new Vector3(5, 0, 2)],
  "round several": [DOOR, new Vector3(3, 0, -3), new Vector3(3, 0, 1), new Vector3(-1, 0, 1), new Vector3(-1, 0, 4)],
} as const;
const CASES = Object.entries(WAYS).flatMap(([name, way]) => [0.5, 1, 3].map((pace) => ({ name, way, pace })));
/** How far the bed reaches from its middle along and across, and how far a limb may stand over its edge. */
const BED = { along: 0.92, across: 0.31, limb: 0.11 };
const HARDLY = 0.02;

/** How far the solids of somebody reach, in the measures of what it lies on. */
const reachIn = (somebody: Object3D, home: Object3D): Box3 => {
  const toHome = new Matrix4().copy(home.matrixWorld).invert();
  const box = new Box3();
  somebody.traverse((part) => {
    if (!(part instanceof Mesh) || !part.visible) return;
    const { geometry } = part as Mesh;
    const place = new Matrix4().multiplyMatrices(toHome, part.matrixWorld);
    const corners = geometry.getAttribute("position");
    for (let index = 0; index < corners.count; index += 1) box.expandByPoint(new Vector3().fromBufferAttribute(corners, index).applyMatrix4(place));
  });
  return box;
};

describe("the stretcher crew", () => {
  beforeEach(() => { vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue(null); });

  it.each(CASES)("carries somebody on its back within the stretcher all the way out, $name at pace $pace", ({ way, pace }) => {
    const patient = new Robot({ id: "gemini", host: "antigravity", connection: null, name: "Gemini", colour: "#2f8f5b", subagent: false, twin: null }, "Gemini");
    patient.group.position.copy(way.at(-1) ?? DOOR).setY(0.2).z -= 0.85;
    patient.pose(POSES.slump, true);
    const crew = new Crew(patient, way, 0);
    const scene = new Scene().add(patient.group, crew.group);
    const stretcher = scene.getObjectByName("stretcher");
    if (stretcher === undefined) throw new Error("no stretcher");
    crew.call();
    let carried = 0;
    let lying = 0;
    for (let time = 0; time < 200 && !crew.gone; time += FRAME) {
      if (crew.here) patient.pose(POSES.lie);
      crew.live(time, FRAME, pace);
      patient.live(time, FRAME * pace);
      scene.updateMatrixWorld(true);
      lying += crew.here ? FRAME * pace : 0;
      // The first second it is still being lifted.
      if (lying < 1.2 || !patient.group.visible) continue;
      carried += 1;
      const { min, max } = reachIn(patient.body.parent ?? patient.group, stretcher);
      expect(Math.max(max.z, -min.z)).toBeLessThan(BED.along + HARDLY);
      expect(Math.max(max.x, -min.x)).toBeLessThan(BED.across + BED.limb);
      expect(min.y).toBeGreaterThan(-HARDLY);
      // Its face is up, its head at the pillow.
      const [head, feet] = [new Vector3(0, 1, 0), new Vector3()].map((point) => stretcher.worldToLocal(patient.group.localToWorld(point)));
      expect((head?.z ?? 0) - (feet?.z ?? 0)).toBeGreaterThan(1);
      expect(new Vector3(0, 0, 1).transformDirection(patient.group.matrixWorld).y).toBeGreaterThan(0.99);
    }
    expect(crew.gone).toBe(true);
    expect(carried).toBeGreaterThan(5);
    discard(scene);
  });
});
