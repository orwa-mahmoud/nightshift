import { REVIEW_STEPS } from "@contracts/timeline";
import type { Vector3Like } from "three";
import { SECOND_MS } from "@core/time";
import { type Expression, EXPRESSIONS } from "./figure";
import { countBy } from "./timing";

type Kind = typeof REVIEW_STEPS;

/** One recorded step, `at` a moment of the shift in milliseconds; `by` is the figure that did it. */
export type ReviewStep =
  | { readonly kind: Kind["finished"] | Kind["asked"] | Kind["fixStarted"] | Kind["fixed"] | Kind["askedAgain"]; readonly at: number; readonly by: string }
  | { readonly kind: Kind["findings"]; readonly at: number; readonly serious: boolean }
  | { readonly kind: Kind["changesRequested"] | Kind["approved"] | Kind["integrated"] | Kind["ended"] | Kind["checkFailed"] | Kind["mergeFailed"] | Kind["cancelled"]; readonly at: number };

/** Somebody with a seat at the desk. Seats belong to the desk: a figure still walking to its own is listed, and takes part once it sits. */
export interface ReviewFigure {
  readonly id: string;
  readonly role: "coordinator" | "builder" | "reviewer";
  /** Where it sits, in the world. */
  readonly at: Vector3Like;
  /** The moment of the shift it sits down at this desk. */
  readonly seatedSince: number;
  /** How its character shows; left out or null for none. */
  readonly expression?: Expression | null;
}

/** One item desk at one instant: everything a review shows follows from this and nothing else. */
export interface ReviewScene {
  readonly figures: readonly ReviewFigure[];
  /** Where the item's paper lies on the desk, in the world, and how far it is turned about the vertical. */
  readonly paper: { readonly at: Vector3Like; readonly turn: number };
  /** Where it lies while a Reviewer reads it, within reach of its chair; the same place when left out. */
  readonly reader?: Vector3Like;
  /** The steps recorded for the item. The ones after `clock` have not happened yet. */
  readonly steps: readonly ReviewStep[];
  /** The moment of the shift on screen, in milliseconds. It runs on past the last step while the scene plays, so that step is acted out too. */
  readonly clock: number;
  /** How many milliseconds of the shift one second on screen covers, above 0; a second's worth when live. */
  readonly pace?: number;
  /** Shows every state as it settles, with nothing moving: for reduced motion, and for a clock that was put somewhere and stands there. */
  readonly still: boolean;
}

export const REVIEW_PHASES = {
  working: "working",
  made: "made",
  reading: "reading",
  found: "found",
  returned: "returned",
  fixing: "fixing",
  approved: "approved",
  integrated: "integrated",
  ended: "ended",
  checkFailed: "checkFailed",
  mergeFailed: "mergeFailed",
  cancelled: "cancelled",
} as const;
export type ReviewPhase = (typeof REVIEW_PHASES)[keyof typeof REVIEW_PHASES];

/** Where a review stands: what its recorded steps add up to. */
export interface ReviewState {
  readonly phase: ReviewPhase;
  /** When the step that led here happened. */
  readonly since: number;
  /** How many times the work was made, and how many times it was read. */
  readonly revision: number;
  readonly round: number;
  readonly makerId: string | null;
  readonly madeAt: number | null;
  readonly reviewerId: string | null;
  /** What was found in the revision on the desk. */
  readonly findings: { readonly at: number; readonly serious: boolean } | null;
  /** When the revision on the desk was approved; null unless it was. */
  readonly approvedAt: number | null;
  /** Who was handed the paper back. */
  readonly returnedTo: string | null;
}

const START: ReviewState = { phase: REVIEW_PHASES.working, since: -Infinity, revision: 0, round: 0, makerId: null, madeAt: null, reviewerId: null, findings: null, approvedAt: null, returnedTo: null };

type ByStep = Extract<ReviewStep, { readonly by: string }>;
type FindingsStep = Extract<ReviewStep, { readonly serious: boolean }>;

/** The review after the maker finishes or fixes the work. */
const afterMade = (state: ReviewState, step: ByStep, since: number): ReviewState => {
  if (state.phase === REVIEW_PHASES.made && state.makerId === step.by) return state;
  return { ...state, phase: REVIEW_PHASES.made, since, makerId: step.by, madeAt: since, revision: state.revision + 1, findings: null, approvedAt: null, returnedTo: null };
};

/** The review after a Reviewer takes it up. */
const afterAsked = (state: ReviewState, step: ByStep, since: number): ReviewState => {
  const reading = state.phase === REVIEW_PHASES.reading;
  if (reading && state.reviewerId === step.by) return state;
  return { ...state, phase: REVIEW_PHASES.reading, since, reviewerId: step.by, round: reading ? state.round : state.round + 1, findings: null, approvedAt: null };
};

/** The review after findings on the revision on the desk. */
const afterFindings = (state: ReviewState, step: FindingsStep, since: number): ReviewState =>
  ({ ...state, phase: REVIEW_PHASES.found, since, findings: { at: since, serious: step.serious || (state.phase === REVIEW_PHASES.found && state.findings?.serious === true) }, approvedAt: null });

/** What one more step makes of a review. A step recorded twice changes nothing the second time. */
const after = (state: ReviewState, step: ReviewStep): ReviewState => {
  const { phase } = state;
  const since = step.at;
  switch (step.kind) {
    case REVIEW_STEPS.finished:
    case REVIEW_STEPS.fixed:
      return afterMade(state, step, since);
    case REVIEW_STEPS.asked:
    case REVIEW_STEPS.askedAgain:
      return afterAsked(state, step, since);
    case REVIEW_STEPS.findings:
      return afterFindings(state, step, since);
    case REVIEW_STEPS.changesRequested:
      if (phase === REVIEW_PHASES.returned) return state;
      return { ...state, phase: REVIEW_PHASES.returned, since, approvedAt: null, returnedTo: state.makerId };
    case REVIEW_STEPS.fixStarted:
      if (phase === REVIEW_PHASES.fixing && state.makerId === step.by) return state;
      return { ...state, phase: REVIEW_PHASES.fixing, since, makerId: step.by, approvedAt: null };
    case REVIEW_STEPS.approved:
      if (phase === REVIEW_PHASES.approved) return state;
      return { ...state, phase: REVIEW_PHASES.approved, since, approvedAt: since };
    case REVIEW_STEPS.integrated:
      if (phase === REVIEW_PHASES.integrated) return state;
      return { ...state, phase: REVIEW_PHASES.integrated, since };
    case REVIEW_STEPS.checkFailed:
    case REVIEW_STEPS.mergeFailed:
      if (phase === step.kind) return state;
      return { ...state, phase: step.kind, since };
    case REVIEW_STEPS.ended:
    case REVIEW_STEPS.cancelled:
      // What was merged stays merged when a session closes afterwards.
      if (phase === step.kind || phase === REVIEW_PHASES.integrated) return state;
      return { ...state, phase: step.kind, since, approvedAt: null };
  }
};

/** A review after each of its steps. */
interface Course {
  readonly times: readonly number[];
  readonly states: readonly ReviewState[];
}
const courses = new WeakMap<readonly ReviewStep[], Course>();
/** A review is read once, however many frames ask where it stands: an item may have gone back and forth for days. */
const courseOf = (steps: readonly ReviewStep[]): Course => {
  const known = courses.get(steps);
  if (known !== undefined) return known;
  const ordered = [...steps].sort((left, right) => left.at - right.at);
  const states: ReviewState[] = [];
  for (const step of ordered) states.push(after(states.at(-1) ?? START, step));
  const course = { times: ordered.map(({ at }) => at), states };
  courses.set(steps, course);
  return course;
};

/** Where the review stands at `clock`, whatever order its steps were handed over in. */
export const reviewAt = (steps: readonly ReviewStep[], clock: number): ReviewState => {
  const { times, states } = courseOf(steps);
  return states[countBy(times, clock) - 1] ?? START;
};

/** What a figure does at the desk. */
export type ReviewAction = "present" | "watch" | "don" | "read" | "inspect" | "point" | "exasperated" | "scratch" | "hand" | "hold" | "fix" | "stamp" | "thumbsUp" | "cheer" | "collect" | "shrug";

/** The paper, or the figure by that id. */
export type ReviewLook = { readonly paper: true } | { readonly figure: string };

export interface ReviewAct {
  readonly id: string;
  readonly action: ReviewAction;
  /** How far through it is, from 0 to 1, for what is done once; 1 for what goes on. */
  readonly share: number;
  /** How many seconds it has gone on, for what repeats; 0 when nothing moves. */
  readonly held: number;
  readonly look: ReviewLook;
}

/** Where the paper is: at its place on the desk, before the Reviewer, or in somebody's hand. */
export type PaperSpot = { readonly on: "desk" } | { readonly on: "reader" } | { readonly on: "hand"; readonly id: string };

export type ReviewSign = "failed" | "ended" | "cancelled";

/** What there is to see at one instant. */
export interface ReviewMoment {
  readonly state: ReviewState;
  /** One act for each figure the review has a part for. The others do what they were doing. */
  readonly acts: readonly ReviewAct[];
  /** The paper on its way from one spot to the next, there once `share` is 1; null while there is none. */
  readonly paper: { readonly from: PaperSpot; readonly to: PaperSpot; readonly share: number } | null;
  /** Whether the red notes are on it. */
  readonly noted: boolean;
  readonly stamped: boolean;
  /** Who has the glasses, worn once `share` is 1. */
  readonly glasses: { readonly id: string; readonly share: number } | null;
  /** The mark that stands over the paper when the review stopped short. */
  readonly sign: ReviewSign | null;
}

/** How long each thing takes, in seconds on screen. */
const BEATS = { raise: 0.5, lay: 0.5, draw: 0.5, don: 0.6, point: 0.9, exasperated: 0.9, pick: 0.4, pass: 0.6, down: 0.5, stamp: 0.9, collect: 0.9, shrug: 0.9 } as const;
/** When the stamp touches the paper, as a share of the stamping. */
export const STAMP_TOUCHES = 0.5;

const DESK: PaperSpot = { on: "desk" };
const READER: PaperSpot = { on: "reader" };
const PAPER: ReviewLook = { paper: true };
const SIGNS: Partial<Readonly<Record<ReviewPhase, ReviewSign>>> = { checkFailed: "failed", mergeFailed: "failed", ended: "ended", cancelled: "cancelled" };
/** While these last, the Reviewer keeps its glasses on. */
const WITH_GLASSES: ReadonlySet<ReviewPhase> = new Set([REVIEW_PHASES.reading, REVIEW_PHASES.found, REVIEW_PHASES.returned, REVIEW_PHASES.approved]);

const shareOf = (elapsed: number, seconds: number): number => Math.min(1, Math.max(0, elapsed / seconds));

interface Leg {
  readonly to: PaperSpot;
  readonly seconds: number;
}

/** Where a paper is `elapsed` seconds after it left `from` for each leg in turn. */
const along = (elapsed: number, from: PaperSpot, legs: readonly Leg[]): NonNullable<ReviewMoment["paper"]> => {
  let [left, start] = [elapsed, from];
  for (const { to, seconds } of legs) {
    if (left < seconds) return { from: start, to, share: shareOf(left, seconds) };
    left -= seconds;
    start = to;
  }
  return { from: start, to: start, share: 1 };
};

/** The cast and the clock of one instant, and the agents that read them. */
class Instant {
  readonly state: ReviewState;
  /** Seconds on screen since the step that led here. */
  readonly elapsed: number;
  readonly acts = new Map<string, ReviewAct>();

  constructor(private readonly scene: ReviewScene) {
    this.state = reviewAt(scene.steps, scene.clock);
    this.elapsed = this.since(this.state.since);
  }

  since(moment: number): number {
    return this.scene.still ? Infinity : (this.scene.clock - moment) / (this.scene.pace ?? SECOND_MS);
  }

  seat(id: string | null): ReviewFigure | null {
    return this.scene.figures.find((figure) => figure.id === id && figure.seatedSince <= this.scene.clock) ?? null;
  }

  get coordinator(): ReviewFigure | null {
    return this.seat(this.scene.figures.find(({ role }) => role === "coordinator")?.id ?? null);
  }

  /** Gives a figure its part, when there is one at the desk. A figure with two parts plays the later. */
  act(id: string | null, action: ReviewAction, look: ReviewLook = PAPER, elapsed = this.elapsed, seconds = 0): void {
    if (id === null || this.seat(id) === null) return;
    this.acts.set(id, { id, action, look, share: seconds === 0 ? 1 : shareOf(elapsed, seconds), held: Number.isFinite(elapsed) ? Math.max(0, elapsed) : 0 });
  }

  /** In the hand of whoever sits there, else on the desk. */
  hand(id: string | null): PaperSpot {
    return id !== null && this.seat(id) !== null ? { on: "hand", id } : DESK;
  }

  look(id: string | null): ReviewLook {
    return id !== null && this.seat(id) !== null ? { figure: id } : PAPER;
  }
}

type Shown = Pick<ReviewMoment, "paper" | "stamped">;
const lying = (on: PaperSpot, stamped = false): Shown => ({ paper: { from: on, to: on, share: 1 }, stamped });

/** The maker raises a hand and lays the paper down. */
const present = (now: Instant, elapsed: number): Shown => {
  const { makerId } = now.state;
  now.act(makerId, "present", PAPER, elapsed, BEATS.raise);
  const hand = now.hand(makerId);
  return { paper: along(elapsed, hand, [{ to: hand, seconds: BEATS.raise }, { to: DESK, seconds: BEATS.lay }]), stamped: false };
};

const read = (now: Instant): Shown => {
  const { makerId, madeAt, reviewerId, since } = now.state;
  // Asked for in the moment the work was finished: the paper is still being laid down.
  const laying = madeAt === since && now.elapsed < BEATS.raise + BEATS.lay;
  const shown = laying ? present(now, now.elapsed) : lying(DESK);
  if (!laying) now.act(makerId, "watch");
  const reader = now.seat(reviewerId);
  if (reader === null) return shown;
  const seated = now.since(Math.max(since, reader.seatedSince)) - (madeAt === since ? BEATS.raise + BEATS.lay : 0);
  if (seated < BEATS.don) now.act(reader.id, "don", PAPER, seated, BEATS.don);
  else now.act(reader.id, reader.expression === EXPRESSIONS.inspector ? "inspect" : "read", PAPER, seated - BEATS.don);
  return laying ? shown : { paper: along(seated, DESK, [{ to: READER, seconds: BEATS.draw }]), stamped: false };
};

/** How long showing what was found takes. */
const findingsLast = ({ findings }: ReviewState): number => BEATS.point + (findings?.serious === true ? BEATS.exasperated : 0);

const find = (now: Instant): Shown => {
  const { makerId, reviewerId, findings } = now.state;
  const { elapsed } = now;
  const serious = findings?.serious === true;
  now.act(makerId, serious ? "scratch" : "watch");
  if (serious && elapsed >= BEATS.point && elapsed < findingsLast(now.state)) now.act(reviewerId, "exasperated", now.look(makerId), elapsed - BEATS.point);
  else now.act(reviewerId, "point", PAPER, elapsed, BEATS.point);
  return lying(READER);
};

const giveBack = (now: Instant): Shown => {
  const { makerId, reviewerId, findings, since, returnedTo } = now.state;
  // Recorded together with what was found: that is shown first.
  const elapsed = now.elapsed - (findings?.at === since ? findingsLast(now.state) : 0);
  if (elapsed < 0) return find(now);
  const handed = BEATS.pick + BEATS.pass;
  now.act(returnedTo, elapsed < handed ? "hand" : "hold", elapsed < handed ? now.look(reviewerId) : PAPER, elapsed);
  now.act(reviewerId, elapsed < handed ? "hand" : "watch", now.look(makerId), elapsed);
  return { paper: along(elapsed, READER, [{ to: now.hand(reviewerId), seconds: BEATS.pick }, { to: now.hand(returnedTo), seconds: BEATS.pass }]), stamped: false };
};

const fix = (now: Instant): Shown => {
  const { makerId, returnedTo } = now.state;
  const pass = returnedTo === makerId ? 0 : BEATS.pass;
  now.act(returnedTo, "watch", now.look(makerId));
  now.act(makerId, now.elapsed < pass + BEATS.down ? "hold" : "fix", PAPER, now.elapsed);
  return { paper: along(now.elapsed, now.hand(returnedTo), [{ to: now.hand(makerId), seconds: pass }, { to: DESK, seconds: BEATS.down }]), stamped: false };
};

const approve = (now: Instant): Shown => {
  const { makerId, reviewerId } = now.state;
  now.act(makerId, "watch", now.look(reviewerId));
  const stamping = now.elapsed < BEATS.stamp;
  if (stamping) now.act(reviewerId, "stamp", PAPER, now.elapsed, BEATS.stamp);
  else now.act(reviewerId, now.seat(reviewerId)?.expression === EXPRESSIONS.cheerful ? "cheer" : "thumbsUp", now.look(makerId), now.elapsed - BEATS.stamp);
  return lying(READER, shareOf(now.elapsed, BEATS.stamp) >= STAMP_TOUCHES);
};

const integrate = (now: Instant): Shown => {
  const { approvedAt, since, makerId, reviewerId } = now.state;
  // Recorded together with the approval: the stamp comes down first.
  const elapsed = now.elapsed - (approvedAt === since ? BEATS.stamp : 0);
  if (elapsed < 0) return approve(now);
  const { coordinator } = now;
  const collector = coordinator?.id ?? null;
  now.act(makerId, "watch", now.look(collector));
  now.act(reviewerId, "watch", now.look(collector));
  now.act(collector, "collect", PAPER, elapsed, BEATS.collect);
  // With no Coordinator at the desk the paper is simply gone from it.
  const from = approvedAt === null ? DESK : READER;
  const paper = coordinator === null ? null : along(elapsed, from, [{ to: now.hand(coordinator.id), seconds: BEATS.collect }]);
  return { paper, stamped: approvedAt !== null };
};

/** A failed check is the maker's to look at, a failed merge the Coordinator's. Neither takes an approval back. */
const fail = (now: Instant): Shown => {
  const { phase, makerId, approvedAt } = now.state;
  const whose = phase === REVIEW_PHASES.mergeFailed ? now.coordinator?.id ?? makerId : makerId;
  now.act(makerId, "watch");
  now.act(whose, now.elapsed < BEATS.shrug ? "shrug" : "watch", PAPER, now.elapsed, BEATS.shrug);
  return lying(approvedAt === null ? DESK : READER, approvedAt !== null);
};

const SHOWN: Readonly<Record<ReviewPhase, (now: Instant) => Shown>> = {
  working: () => ({ paper: null, stamped: false }),
  made: (now) => present(now, now.elapsed),
  reading: read,
  found: find,
  returned: giveBack,
  fixing: fix,
  approved: approve,
  integrated: integrate,
  checkFailed: fail,
  mergeFailed: fail,
  ended: () => lying(DESK),
  cancelled: (now) => (now.state.revision === 0 ? { paper: null, stamped: false } : lying(DESK)),
};

const glassesOf = (now: Instant): ReviewMoment["glasses"] => {
  const reader = now.seat(now.state.reviewerId);
  if (reader === null || !WITH_GLASSES.has(now.state.phase)) return null;
  const act = now.acts.get(reader.id);
  return { id: reader.id, share: act?.action === "don" ? act.share : 1 };
};

/** What a review shows at one instant. The same scene at the same instant always gives the same answer. */
export const momentOf = (scene: ReviewScene): ReviewMoment => {
  const now = new Instant(scene);
  const { state } = now;
  const shown = SHOWN[state.phase](now);
  return { state, ...shown, acts: [...now.acts.values()], noted: state.findings !== null, glasses: glassesOf(now), sign: shown.paper === null ? null : SIGNS[state.phase] ?? null };
};
