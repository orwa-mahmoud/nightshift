import { Vector3 } from "three";
import type { OrbitControls } from "three/examples/jsm/controls/OrbitControls.js";

/** Follows those something happens to, all of them together, and goes back to the view of the room when nothing does. */
export class Director {
  readonly #home = new Vector3();
  readonly #middle = new Vector3();
  readonly #focus = new Vector3();
  readonly #eye = new Vector3();
  readonly #targets: Vector3[] = [];
  #rest = 0;

  constructor(private readonly controls: OrbitControls) {}

  /** Sets the view of the room: where the camera stands, and the point it looks at. */
  frame(eye: Vector3, middle: Vector3): void {
    this.#home.copy(eye);
    this.#middle.copy(middle);
  }

  /** Goes to the view of the room at once. */
  reset(): void {
    this.controls.target.copy(this.#middle);
    this.controls.object.position.copy(this.#home);
    this.controls.update();
  }

  /** `places` are where those stand who something happens to just now. */
  follow(places: Iterable<Vector3>, passed: number, aspect: number): void {
    this.#targets.length = 0;
    this.#targets.push(...places);
    const ease = 1 - Math.exp(-passed * 2.6);
    if (this.#targets.length === 0) {
      this.#rest += passed;
      if (this.#rest < 0.7) return;
      this.#focus.copy(this.#middle);
      this.#eye.copy(this.#home);
    } else {
      this.#rest = 0;
      this.#focus.set(0, 0, 0);
      for (const point of this.#targets) this.#focus.add(point);
      this.#focus.divideScalar(this.#targets.length);
      this.#focus.y = 1.25;
      let radius = 0;
      for (const point of this.#targets) radius = Math.max(radius, Math.hypot(this.#focus.x - point.x, this.#focus.z - point.z));
      const distance = Math.min(this.#home.distanceTo(this.#middle), Math.max(7.6, (radius + 1.75) * 4 / aspect));
      this.#eye.set(-0.28, 0.46, 1).normalize().multiplyScalar(distance).add(this.#focus);
    }
    this.controls.target.lerp(this.#focus, ease);
    this.controls.object.position.lerp(this.#eye, ease);
  }
}
