import { Group, type Vector3 } from "three";
import { Crew } from "./crew";
import type { Robot } from "./robot";
import { discard } from "./shapes";

/** One crew sets off this long after the one before it, so several are each seen. */
const NEXT_CREW = 1.1;

/** The stretchers on the floor, each with the desk it goes to. */
export class Crews {
  readonly group = new Group();
  #crews: { readonly crew: Crew; readonly deskId: string }[] = [];

  /** Has a crew stand ready to take somebody off from a desk along `way`; it sets off once it is called. */
  ready(patient: Robot, deskId: string, way: readonly Vector3[]): Crew {
    const crew = new Crew(patient, way, this.#crews.filter((each) => !each.crew.gone).length * NEXT_CREW);
    this.#crews.push({ crew, deskId });
    this.group.add(crew.group);
    return crew;
  }

  /** Whether no stretcher still carries somebody off from a desk. */
  cleared(deskId: string): boolean {
    return this.#crews.every((each) => each.deskId !== deskId || each.crew.gone);
  }

  /** The longest it takes until every one of them has come and gone, in seconds. */
  get longest(): number {
    return Math.max(0, ...this.#crews.map(({ crew }) => crew.comesWithin)) + Crew.leavesWithin;
  }

  /** Where each is just now. */
  get positions(): readonly Vector3[] {
    return this.#crews.map(({ crew }) => crew.group.position);
  }

  /** Sends every one of them away at once. */
  dismiss(): void {
    for (const { crew } of this.#crews) discard(crew.group);
    this.#crews = [];
  }

  /** Moves them on by one frame; those who are out of the door are gone. */
  live(time: number, passed: number, pace: number): void {
    for (const { crew } of this.#crews) crew.live(time, passed, pace);
    this.#crews = this.#crews.filter(({ crew }) => {
      if (!crew.gone) return true;
      discard(crew.group);
      return false;
    });
  }
}
