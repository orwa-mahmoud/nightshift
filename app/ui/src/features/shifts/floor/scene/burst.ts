import { BoxGeometry, Color, Euler, Group, InstancedMesh, Matrix4, MeshLambertMaterial, Quaternion, Vector3 } from "three";
import { CONFETTI } from "./palette";

/** How a cheer looks: one paper's, and that of the whole plan once every item is done. */
export const CHEERS = {
  item: { pieces: 60, lasts: 2.4 },
  plan: { pieces: 260, lasts: 4 },
} as const;
export type Cheer = (typeof CHEERS)[keyof typeof CHEERS];

/** How far before the board the pieces start, so none falls through it. */
const BEFORE = 0.3;
const FALL = 3.6;
/** The air holds the pieces back: none falls faster than this. */
const FASTEST = 1.9;
/** The share of its time in which a piece shrinks to nothing. */
const FADES = 0.35;
const PIECE = new Vector3(0.16, 0.015, 0.1);

interface Piece {
  readonly place: Vector3;
  readonly speed: Vector3;
  readonly turn: Euler;
  /** How fast it tumbles about each axis. */
  readonly tumble: Vector3;
}

const between = (least: number, most: number): number => least + Math.random() * (most - least);

const launched = (width: number): Piece => ({
  place: new Vector3(between(-0.5, 0.5) * width, 0, 0),
  speed: new Vector3(between(-1.3, 1.3), between(1.6, 4), between(0.4, 2.2)),
  turn: new Euler(between(0, Math.PI), between(0, Math.PI), between(0, Math.PI)),
  tumble: new Vector3(between(2, 7), between(1, 4), between(2, 7)),
});

/** Confetti before the board: over a paper whose item was just finished, or along the whole plan. */
export class Burst {
  readonly group = new Group();
  readonly #pieces: readonly Piece[];
  readonly #mesh: InstancedMesh;
  readonly #matrix = new Matrix4();
  readonly #turned = new Quaternion();
  readonly #size = new Vector3();
  #age = 0;

  /** `width` is how wide a stretch of the board the pieces start from. */
  constructor(from: Vector3, width: number, private readonly cheer: Cheer) {
    this.group.position.copy(from).z += BEFORE;
    this.#pieces = Array.from({ length: cheer.pieces }, () => launched(width));
    this.#mesh = new InstancedMesh(new BoxGeometry(PIECE.x, PIECE.y, PIECE.z), new MeshLambertMaterial(), cheer.pieces);
    this.#mesh.frustumCulled = false;
    this.#pieces.forEach((_, index) => { this.#mesh.setColorAt(index, new Color(CONFETTI[index % CONFETTI.length])); });
    this.group.add(this.#mesh);
    this.live(0);
  }

  /** Moves the pieces on by `passed` seconds; false once they have all come down. */
  live(passed: number): boolean {
    this.#age += passed;
    const left = 1 - this.#age / this.cheer.lasts;
    this.#size.setScalar(Math.min(1, Math.max(0, left / FADES)));
    this.#pieces.forEach(({ place, speed, turn, tumble }, index) => {
      speed.y = Math.max(-FASTEST, speed.y - FALL * passed);
      place.addScaledVector(speed, passed);
      turn.set(turn.x + tumble.x * passed, turn.y + tumble.y * passed, turn.z + tumble.z * passed);
      this.#mesh.setMatrixAt(index, this.#matrix.compose(place, this.#turned.setFromEuler(turn), this.#size));
    });
    this.#mesh.instanceMatrix.needsUpdate = true;
    return left > 0;
  }
}
