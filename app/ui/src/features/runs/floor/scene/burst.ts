import { Group, Mesh, Vector3 } from "three";
import { block } from "./shapes";

const PIECES = 26;
const LASTS = 1.6;
const FALL = 5.5;
const COLORS = ["#6f7fd8", "#f2b04c", "#58b09c", "#e57373", "#9b7fd4"];

/** A handful of confetti over a desk whose item was just finished. */
export class Burst {
  readonly group = new Group();
  readonly #speeds: Vector3[] = [];
  #age = 0;

  constructor(from: Vector3) {
    this.group.position.set(from.x, 1.9, from.z - 0.2);
    for (let index = 0; index < PIECES; index += 1) {
      const piece = block(0.09, 0.02, 0.06, COLORS[index % COLORS.length] ?? "#ffffff", 0.01);
      piece.castShadow = false;
      this.group.add(piece);
      const angle = (index / PIECES) * Math.PI * 2;
      const reach = 0.7 + (index % 4) * 0.35;
      this.#speeds.push(new Vector3(Math.cos(angle) * reach, 2.6 + (index % 5) * 0.4, Math.sin(angle) * reach));
    }
  }

  /** Moves the pieces on by `passed` seconds; false once they have all come down. */
  live(passed: number): boolean {
    this.#age += passed;
    this.group.children.forEach((piece, index) => {
      const speed = this.#speeds[index];
      if (speed === undefined || !(piece instanceof Mesh)) return;
      speed.y -= FALL * passed;
      piece.position.addScaledVector(speed, passed);
      piece.rotation.x += passed * (4 + (index % 3));
      piece.rotation.z += passed * 5;
      piece.scale.setScalar(Math.max(0.01, 1 - this.#age / LASTS));
    });
    return this.#age < LASTS;
  }
}
