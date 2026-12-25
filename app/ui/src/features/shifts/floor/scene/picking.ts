/** What a click on the floor lands on. */
import { type Camera, type Object3D, Raycaster, type Scene, Vector2 } from "three";
import type { Paper } from "../stage";

/** What a click on the floor landed on. */
export type FloorPick = { readonly kind: "station"; readonly itemId: string } | { readonly kind: "worker"; readonly workerId: string } | { readonly kind: "decision"; readonly decisionId: string };

/** A press that moves less than this many pixels is a click; more is a drag of the camera. */
const CLICK_SLOP_PX = 5;

export const mark = (pick: FloorPick | null, ...nodes: readonly Object3D[]): void => {
  for (const node of nodes) node.userData = pick === null ? {} : { pick };
};

/** What a part stands for: its own mark, or that of the nearest thing it belongs to. */
const pickOf = (node: Object3D | null): FloorPick | undefined => {
  if (node === null) return undefined;
  return (node.userData as { pick?: FloorPick }).pick ?? pickOf(node.parent);
};

/** Whether a part is shown: hidden with anything it belongs to. */
const isShown = (node: Object3D | null): boolean => node === null || (node.visible && isShown(node.parent));

export const decisionPick = (papers: readonly Paper[]): FloorPick | null => {
  const decisionId = papers.flatMap((paper) => paper.decisionIds).at(-1);
  return decisionId === undefined ? null : { kind: "decision", decisionId };
};

/** What the pointer at `at`, from -1 to 1 across the picture and up it, is over: the nearest part on show that stands for something. */
const pickAt = (at: Vector2, scene: Scene, camera: Camera): FloorPick | undefined => {
  const raycaster = new Raycaster();
  raycaster.setFromCamera(at, camera);
  for (const hit of raycaster.intersectObjects(scene.children, true)) {
    const pick = pickOf(hit.object);
    if (pick !== undefined && isShown(hit.object)) return pick;
  }
  return undefined;
};

interface PointerParts {
  readonly canvas: HTMLCanvasElement;
  readonly scene: Scene;
  readonly camera: Camera;
  readonly onPick: (pick: FloorPick) => void;
  /** The person turns the view, by a drag, a second finger or the wheel. */
  readonly onTurn: () => void;
}

/** The person's pointer on the floor: a click picks what is under it, anything more turns the view. */
export class FloorPointer {
  #pressedAt: Vector2 | null = null;

  constructor(private readonly parts: PointerParts) {
    const { canvas } = parts;
    canvas.addEventListener("pointerdown", this.#press);
    canvas.addEventListener("pointermove", this.#drag);
    canvas.addEventListener("pointerup", this.#release);
    canvas.addEventListener("pointercancel", this.#cancel);
    canvas.addEventListener("wheel", this.#turn, { passive: true });
  }

  /** Whether it is held down now. */
  get pressed(): boolean {
    return this.#pressedAt !== null;
  }

  dispose(): void {
    const { canvas } = this.parts;
    canvas.removeEventListener("pointerdown", this.#press);
    canvas.removeEventListener("pointermove", this.#drag);
    canvas.removeEventListener("pointerup", this.#release);
    canvas.removeEventListener("pointercancel", this.#cancel);
    canvas.removeEventListener("wheel", this.#turn);
  }

  readonly #turn = (): void => { this.parts.onTurn(); };

  readonly #cancel = (): void => {
    this.#pressedAt = null;
  };

  readonly #drag = (event: PointerEvent): void => {
    if (this.#pressedAt === null || this.#pressedAt.distanceTo(new Vector2(event.clientX, event.clientY)) <= CLICK_SLOP_PX) return;
    this.#turn();
    this.#cancel();
  };

  readonly #press = (event: PointerEvent): void => {
    if (this.#pressedAt !== null) {
      this.#turn();
      this.#cancel();
      return;
    }
    this.#pressedAt = new Vector2(event.clientX, event.clientY);
  };

  /** A release close to where the press began picks what is under it; the camera's own drag does not. */
  readonly #release = (event: PointerEvent): void => {
    const pressed = this.#pressedAt;
    this.#pressedAt = null;
    if (pressed === null || pressed.distanceTo(new Vector2(event.clientX, event.clientY)) > CLICK_SLOP_PX) return;
    const { canvas, scene, camera, onPick } = this.parts;
    const bounds = canvas.getBoundingClientRect();
    const pick = pickAt(new Vector2(((event.clientX - bounds.left) / bounds.width) * 2 - 1, -((event.clientY - bounds.top) / bounds.height) * 2 + 1), scene, camera);
    if (pick !== undefined) onPick(pick);
  };
}
