import { AGENT_ROLES } from "@contracts/shifts";
import { REVIEW_STEPS } from "@contracts/timeline";
import { SECOND_MS } from "@core/time";
import { Group } from "three";
import { type AllowanceNames, energyAt, type EnergyMoment, type FloorActivity, NO_ACTIVITY } from "../activity";
import { COORDINATOR, workerId } from "../replay";
import { SIDES } from "../seating";
import { type BoardWords, type CompetitionInput, CompetitionTable, type SeatedFigure } from "./competition";
import { atTable } from "./cues";
import type { Desk } from "./desk";
import { EnergyStation } from "./energy";
import type { Spot } from "./energy-route";
import type { EnergyConnection, EnergyInput } from "./energy-state";
import type { EnergyWords } from "./energy-words";
import type { DirectedFigure, Posture } from "./figure";
import type { DeskPlan, FloorPlan, SeatPlan } from "./plan";
import { Review } from "./review";
import { REVIEW_PHASES, type ReviewFigure, type ReviewScene, type ReviewStep } from "./review-state";
import { lasting, type SceneClock, type Timing, untilNext } from "./timing";

/** The words of the scenes, in the reader's language. */
export interface SceneWords extends AllowanceNames, BoardWords {
  readonly energy: EnergyWords;
}

/** What the scenes need of the floor they play on. */
export interface ShowHost {
  /** An agent's figure in its chair; undefined while it has none or is on its way. */
  readonly figureOf: (agentId: string) => DirectedFigure | undefined;
  /** When an agent was seen to sit down, in the shift's time; null when it sat there from the start. */
  readonly satAt: (agentId: string) => number | null;
  readonly deskOf: (deskId: string) => Desk | undefined;
  /** Whether a desk is on its way to its place: nothing is acted there before it stands. */
  readonly rolls: (deskId: string) => boolean;
}

/** One frame of the floor. `seated` is another number each time somebody sits down or gets up, or a desk comes to its place. */
export interface Frame {
  readonly plan: FloorPlan;
  readonly clock: SceneClock;
  readonly timing: Timing;
  readonly seated: number;
  /** The left end of the row of dispensers. */
  readonly station: Spot;
}

/** Waiting at a limit: both hands by the empty cup, the head low. */
const WAITING: Posture = { arms: [{ raise: -0.35, out: 0 }, { raise: -0.75, out: 0.3 }], lean: 0.1 };
const CAST_DOWN = { nod: 0.42, turn: 0, tilt: 0.1 } as const;

const SCENES = { review: "review", competition: "competition" } as const;
type SceneKind = (typeof SCENES)[keyof typeof SCENES];

const lastBy = (steps: readonly { readonly at: number }[] | undefined, at: number): number => steps?.findLast((step) => step.at <= at)?.at ?? -Infinity;

/** Whether somebody was asked to read the work by then: what was made and merged without it is no review. */
const isRead = (steps: readonly ReviewStep[] | undefined, at: number): boolean => steps?.some((step) => step.at <= at && step.kind === REVIEW_STEPS.asked) === true;

/**
 * The scene at an item's desk at an instant: whichever of its review and its competition something last
 * happened in, so one alone directs the figures there. A competition keeps its desk through the merge of
 * what it chose.
 */
export const sceneAt = ({ reviews, competitions }: FloorActivity, itemId: string, at: number): SceneKind | null => {
  const steps = reviews.get(itemId);
  const [review, competition] = [lastBy(steps, at), lastBy(competitions.get(itemId)?.steps, at)];
  if (review === -Infinity && competition === -Infinity) return null;
  return review >= competition && (competition === -Infinity || isRead(steps, at)) ? SCENES.review : SCENES.competition;
};

const REVIEW_ROLES: Partial<Readonly<Record<SeatPlan["role"], ReviewFigure["role"]>>> = { [COORDINATOR]: "coordinator", [AGENT_ROLES.builder]: "builder", [AGENT_ROLES.reviewer]: "reviewer" };

/** What plays at one desk. */
interface DeskScene {
  readonly kind: SceneKind;
  /** Takes the seats and the records as they are now. */
  seat(desk: DeskPlan, activity: FloorActivity): void;
  show(clock: SceneClock): void;
  dispose(): void;
}

const mutable = <T>(value: T): { -readonly [K in keyof T]: T[K] } => value;

class DeskReview implements DeskScene {
  readonly kind = SCENES.review;
  readonly #review = new Review();
  readonly #players = new Map<string, DirectedFigure>();
  #scene: ReviewScene | null = null;

  constructor(private readonly deskId: string, private readonly itemId: string, private readonly host: ShowHost, room: Group) {
    room.add(this.#review.group);
  }

  seat({ seats, paper, papers }: DeskPlan, { reviews }: FloorActivity): void {
    this.#players.clear();
    const figures = seats.flatMap(({ agentId, role, at, since, character }): readonly ReviewFigure[] => {
      const part = REVIEW_ROLES[role];
      if (part === undefined) return [];
      const figure = this.host.figureOf(agentId);
      if (figure !== undefined) this.#players.set(agentId, figure);
      // Somebody on the way takes part once it sits, and from then on.
      return [{ id: agentId, role: part, at, seatedSince: figure === undefined ? Infinity : Math.max(since, this.host.satAt(agentId) ?? since), expression: character?.expression ?? null }];
    });
    this.#scene = { figures, paper, reader: papers.get(workerId(AGENT_ROLES.reviewer, null, this.itemId)) ?? paper.at, steps: reviews.get(this.itemId) ?? [], clock: 0, pace: SECOND_MS, still: true };
  }

  show(clock: SceneClock): void {
    if (this.#scene === null) return;
    const scene = mutable(this.#scene);
    scene.clock = clock.at;
    scene.pace = lasting(clock, 1);
    scene.still = clock.still;
    const { paper, state } = this.#review.show(scene, this.#players);
    this.host.deskOf(this.deskId)?.layAside(paper !== null || state.phase === REVIEW_PHASES.integrated);
  }

  dispose(): void {
    this.#review.dispose();
    this.host.deskOf(this.deskId)?.layAside(false);
  }
}

class DeskCompetition implements DeskScene {
  readonly kind = SCENES.competition;
  readonly #table: CompetitionTable;
  readonly #figures = new Map<string, SeatedFigure>();
  #input: CompetitionInput | null = null;

  constructor(private readonly deskId: string, private readonly itemId: string, private readonly host: ShowHost, words: BoardWords, room: Group) {
    this.#table = new CompetitionTable({ figureOf: (agentId) => this.#figures.get(agentId), words });
    room.add(this.#table.group);
  }

  seat({ middle, width, papers, seats }: DeskPlan, { competitions }: FloorActivity): void {
    const record = competitions.get(this.itemId);
    if (record === undefined) return;
    const seated = new Map<string, SeatedFigure>();
    for (const { agentId, side } of seats) {
      const figure = this.host.figureOf(agentId);
      // Those who make the work turn from their screens to the Judges across from them.
      if (figure !== undefined) seated.set(agentId, atTable(figure, side === SIDES.near ? Math.PI : 0));
    }
    this.#figures.clear();
    for (const [agentId, figure] of seated) this.#figures.set(agentId, figure);
    const of = (role: SeatPlan["role"]) => seats.flatMap((seat) => (seat.role === role && seat.number !== null && seated.has(seat.agentId) ? [{ ...seat, number: seat.number }] : []));
    this.#input = {
      desk: { x: middle.x, z: middle.z, width },
      papers: new Map(record.candidates.flatMap(({ number }) => {
        const place = papers.get(workerId(AGENT_ROLES.builder, number, this.itemId));
        return place === undefined ? [] : [[number, place] as const];
      })),
      builders: of(AGENT_ROLES.builder).map(({ agentId, number, at }) => ({ agentId, candidate: number, seat: at })),
      judges: of(AGENT_ROLES.judge).map(({ agentId, number, at, character }) => ({ agentId, judge: number, seat: at, expression: character?.expression ?? null })),
      record,
      clock: { at: 0, gesture: SECOND_MS },
      reducedMotion: false,
    };
  }

  show(clock: SceneClock): void {
    if (this.#input === null) return;
    const input = mutable(this.#input);
    input.clock = { at: clock.at, gesture: lasting(clock, 1) };
    input.reducedMotion = clock.still;
    this.#table.show(input);
    const desk = this.host.deskOf(this.deskId);
    desk?.layAside(true);
    desk?.clearTop(true);
  }

  dispose(): void {
    this.#table.dispose();
    const desk = this.host.deskOf(this.deskId);
    desk?.layAside(false);
    desk?.clearTop(false);
  }
}

/**
 * What is acted at the desks and at the energy station: reviews, competitions and shared allowances. It
 * plays each scene for the instant it is given, in the seats the plan gives, and keeps nothing of one
 * instant for the next but the meshes. `group` holds world coordinates.
 */
export class Shows {
  readonly group = new Group();
  readonly #scenes = new Map<string, DeskScene>();
  readonly #station = new EnergyStation();
  /** Those it has wait at a limit. */
  readonly #waiting = new Map<string, DirectedFigure>();
  #activity: FloorActivity = NO_ACTIVITY;
  #words: SceneWords | null = null;
  #frame: Frame | null = null;
  #energy: EnergyMoment | null = null;
  #input: EnergyInput | null = null;

  constructor(private readonly host: ShowHost) {
    this.group.add(this.#station.group);
  }

  /** What there is to show from now on, and in which words. */
  follow(activity: FloorActivity, words: SceneWords): void {
    this.#activity = activity;
    this.#words = words;
    this.#frame = null;
    this.#energy = null;
    this.#input = null;
    if (activity.readings.length === 0) {
      this.#letGo(null);
      this.#station.clear();
    }
  }

  /** Shows one instant. Where nothing moves and nothing changed, there is nothing to do. */
  show(frame: Frame): void {
    const before = this.#frame;
    const moved = before?.plan !== frame.plan || before.seated !== frame.seated;
    if (!moved && frame.clock.still && before.clock.still && before.clock.at === frame.clock.at) return;
    this.#frame = frame;
    for (const desk of frame.plan.desks) this.#playAt(desk, frame.clock, moved);
    if (moved) {
      for (const [id, scene] of this.#scenes) {
        if (frame.plan.desks.some((desk) => desk.id === id)) continue;
        scene.dispose();
        this.#scenes.delete(id);
      }
    }
    this.#supply(frame, moved);
  }

  dispose(): void {
    for (const scene of this.#scenes.values()) scene.dispose();
    this.#scenes.clear();
    this.#letGo(null);
    this.#station.dispose();
    this.group.removeFromParent();
  }

  #playAt(desk: DeskPlan, clock: SceneClock, moved: boolean): void {
    const kind = desk.itemId === null || this.host.rolls(desk.id) ? null : sceneAt(this.#activity, desk.itemId, clock.at);
    let scene = this.#scenes.get(desk.id);
    if ((scene?.kind ?? null) !== kind) {
      scene?.dispose();
      this.#scenes.delete(desk.id);
      // Whoever waited there has a part now, or has none any more.
      this.#letGo(null);
      this.#input = null;
      if (kind === null || desk.itemId === null) return;
      scene = this.#begin(kind, desk.id, desk.itemId);
      this.#scenes.set(desk.id, scene);
      scene.seat(desk, this.#activity);
    } else if (moved) scene?.seat(desk, this.#activity);
    scene?.show(clock);
  }

  #begin(kind: SceneKind, deskId: string, itemId: string): DeskScene {
    if (kind === SCENES.review) return new DeskReview(deskId, itemId, this.host, this.group);
    const words: BoardWords = { say: (fact) => this.#words?.say(fact) ?? "", judge: (number) => this.#words?.judge(number) ?? "", ballot: (status, strategy) => this.#words?.ballot(status, strategy) ?? "" };
    return new DeskCompetition(deskId, itemId, this.host, words, this.group);
  }

  /** The dispensers and the tubes to the seats that draw on them. */
  #supply({ plan, clock, timing, station }: Frame, moved: boolean): void {
    const words = this.#words;
    if (words === null || this.#activity.readings.length === 0) return;
    const known = this.#energy;
    const energy = known !== null && clock.at >= known.from && clock.at < known.until ? known : energyAt(this.#activity, clock.at, words);
    if (energy !== known || moved || this.#input === null) {
      this.#energy = energy;
      const { layout } = this.#input ?? {};
      const connections = this.#connect(plan, energy);
      this.#input = {
        clock: { time: clock.at, pace: clock.pace },
        dispensers: energy.dispensers,
        connections,
        layout: layout !== undefined && !moved ? layout : { station, bounds: plan.bounds, obstacles: plan.obstacles },
        reducedMotion: clock.still,
      };
    }
    const input = mutable(this.#input);
    // While a shift plays, what changes at one moment has settled by the next.
    input.clock = timing.kind === "plays" ? { time: clock.at, pace: clock.pace, settles: (from) => untilNext(timing.times, from) } : { time: clock.at, pace: clock.pace };
    input.reducedMotion = clock.still;
    this.#station.update(input, words.energy);
  }

  #connect(plan: FloorPlan, { draws }: EnergyMoment): readonly EnergyConnection[] {
    const waiting = new Set<string>();
    const connections = plan.desks.flatMap((desk) => desk.seats.flatMap((seat): readonly EnergyConnection[] => {
      const draw = draws.get(seat.agentId);
      const figure = this.host.figureOf(seat.agentId);
      if (figure === undefined) return [];
      // Where allowances are read at all, an agent whose own is not known is shown as that.
      if (draw === undefined) return [{ seatId: seat.id, dispenserId: null, seat: seat.at, working: seat.working, waitsSince: null }];
      if (draw.waitsSince !== null && !this.#scenes.has(desk.id)) {
        waiting.add(seat.agentId);
        this.#waiting.set(seat.agentId, figure);
        figure.pose(WAITING);
        figure.gaze(CAST_DOWN);
      }
      return [{ seatId: seat.id, dispenserId: draw.dispenserId, seat: seat.at, working: seat.working, waitsSince: draw.waitsSince }];
    }));
    this.#letGo(waiting);
    return connections;
  }

  /** Gives back everyone who waited and is not among `kept`. */
  #letGo(kept: ReadonlySet<string> | null): void {
    for (const [agentId, figure] of this.#waiting) {
      if (kept?.has(agentId) === true) continue;
      this.#waiting.delete(agentId);
      figure.pose(null);
      figure.gaze(null);
    }
  }
}
