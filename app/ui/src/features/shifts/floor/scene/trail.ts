import { Vector3 } from "three";

/** How far before and after a corner it is rounded. */
const ROUNDED = 0.6;
/** Points nearer to each other than this are one. */
const CLOSE = 0.02;

/** A turn from one facing to another the short way round, `share` of it. */
export const turnTo = (from: number, to: number, share: number): number => from + Math.atan2(Math.sin(to - from), Math.cos(to - from)) * share;

/** A way over the floor as one line, measured from its start, its corners rounded as somebody walks them. It goes straight on past both ends. */
export class Trail {
  readonly length: number;
  readonly #legs: readonly { readonly from: Vector3; readonly along: Vector3; readonly start: number }[];

  constructor(points: readonly Vector3[]) {
    let length = 0;
    this.#legs = points.slice(1).flatMap((to, index) => {
      const from = points[index] ?? to;
      const [start, reach] = [length, from.distanceTo(to)];
      if (reach < CLOSE) return [];
      length += reach;
      return [{ from, along: to.clone().sub(from).divideScalar(reach), start }];
    });
    this.length = length;
  }

  #on(distance: number): Vector3 {
    const leg = this.#legs.findLast(({ start }) => start <= distance) ?? this.#legs[0];
    return leg === undefined ? new Vector3() : leg.from.clone().addScaledVector(leg.along, distance - leg.start);
  }

  at(distance: number): Vector3 {
    return this.#on(distance - ROUNDED).add(this.#on(distance + ROUNDED)).multiplyScalar(0.5);
  }

  /** Which way somebody faces who walks it forward there. */
  facing(distance: number): number {
    const way = this.#on(distance + ROUNDED).sub(this.#on(distance - ROUNDED));
    return Math.atan2(way.x, way.z);
  }
}
