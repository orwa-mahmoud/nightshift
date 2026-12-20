import { Vector3 } from "three";
import type { OrbitControls } from "three/examples/jsm/controls/OrbitControls.js";
import type { Robot } from "./robot";

/** Follow the people involved in a handoff together. Keep the whole room when nobody is moving. */
export class Director {
  readonly #home = new Vector3();
  readonly #middle = new Vector3();
  readonly #focus = new Vector3();
  readonly #eye = new Vector3();
  readonly #targets: Vector3[] = [];
  #rest = 0;

  constructor(private readonly controls: OrbitControls) {}

  frame(): void {
    this.#home.copy(this.controls.object.position);
    this.#middle.copy(this.controls.target);
  }

  reset(): void {
    this.controls.target.copy(this.#middle);
    this.controls.object.position.copy(this.#home);
    this.controls.update();
  }

  follow(players: Iterable<{ robot: Robot; errands: { busy: boolean } }>, passed: number, aspect: number): void {
    this.#targets.length = 0;
    for (const { robot, errands } of players) {
      if (errands.busy || robot.engaged) this.#targets.push(robot.group.position);
    }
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
