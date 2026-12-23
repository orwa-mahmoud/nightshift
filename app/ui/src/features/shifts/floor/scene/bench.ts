import { Group } from "three";
import { MATERIALS } from "./palette";
import { at, block, fuse, post } from "./shapes";

/** How much of the bench one figure takes. */
const PLACE = 0.98;
export const SEAT_HEIGHT = 0.46;

export const benchWidth = (seats: number): number => Math.max(2, seats) * PLACE + 0.3;

/** The long bench everyone who worked the shift waits on, with a place for each. */
export class Bench {
  readonly group = new Group();
  readonly #seats: number;

  constructor(seats: number) {
    this.#seats = Math.max(2, seats);
    const width = benchWidth(seats);
    const rug = at(block(width + 0.9, 0.03, 1.9, MATERIALS.cushion, 0.015, { roughness: 1 }), 0, 0.02, 0.35);
    rug.castShadow = false;
    this.group.add(rug, at(block(width, 0.1, 0.62, MATERIALS.wood, 0.05), 0, SEAT_HEIGHT - 0.05, 0), at(block(width, 0.36, 0.09, MATERIALS.wood, 0.045), 0, SEAT_HEIGHT + 0.48, -0.32));
    for (const side of [-1, 1]) {
      this.group.add(at(block(0.1, SEAT_HEIGHT - 0.08, 0.5, MATERIALS.woodDark, 0.03), side * (width / 2 - 0.25), (SEAT_HEIGHT - 0.08) / 2, 0), at(post(0.035, 0.035, 0.62, MATERIALS.woodDark), side * (width / 2 - 0.35), SEAT_HEIGHT + 0.2, -0.32));
    }
    fuse(this.group);
  }

  /** How far along the bench a place is, from its middle. */
  along(index: number): number {
    return (index - (this.#seats - 1) / 2) * PLACE;
  }
}
