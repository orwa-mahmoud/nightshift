import { Group, MathUtils, Mesh, MeshBasicMaterial, type Object3D, PlaneGeometry, type Sprite, Vector3 } from "three";
import type { Strategy, Vote } from "@contracts/timeline";
import { BALLOTS, type BallotState, type CandidateState, type CompetitionClock, type CompetitionFact, type CompetitionRecord, type CompetitionState, competitionAt, PHASES, resolutionFacts, sharersOf } from "./competition-state";
import type { Spot } from "./energy-route";
import { type Expression, EXPRESSIONS } from "./figure";
import { MATERIALS } from "./palette";
import { DESK, PAPER } from "./plan";
import { magnifier } from "./props";
import { POSES } from "./poses";
import { at, badge, ball, block, discard, drawing, FONT, named, post, type Solid, writeLines } from "./shapes";

/** What somebody at the table does with its body. */
export const TABLE_POSES = { listen: POSES.wait, examine: POSES.read, note: "note", present: "present", vote: "vote", celebrate: "celebrate", applaud: "applaud", shrug: "shrug" } as const;
export type TablePose = (typeof TABLE_POSES)[keyof typeof TABLE_POSES];

/** What one figure is to show at this instant. */
export interface Cue {
  readonly pose: TablePose;
  /** How many gestures long the pose has been held: the figure's movement follows from it alone. Always 1 with reduced motion. */
  readonly held: number;
  /** The place in the room it looks at; null for straight ahead. */
  readonly gaze: Vector3 | null;
  /** What it holds, drawn from the grip up; null for empty hands. The table made it and disposes it. */
  readonly prop: Object3D | null;
}

/** An agent's figure, which its owner seats, moves and disposes. */
export interface SeatedFigure {
  /** Null once the table has nothing more for it to do. */
  act(cue: Cue | null): void;
}

/** One item's competition and who sits at its desk, at one instant of the shift. */
export interface CompetitionInput {
  /** The middle of the item's desk, and how wide it is. */
  readonly desk: Spot & { readonly width: number };
  /** Where each candidate's paper lies on the desk; one without a place lies at its far side. */
  readonly papers: ReadonlyMap<number, Spot>;
  /** The Builders at the desk, each with the candidate it built. A candidate whose Builder has left has no entry. */
  readonly builders: readonly { readonly agentId: string; readonly candidate: number; readonly seat: Spot }[];
  /** The Judges at the desk, each with its number in the records. */
  readonly judges: readonly { readonly agentId: string; readonly judge: number; readonly seat: Spot; readonly expression: Expression | null }[];
  readonly record: CompetitionRecord;
  readonly clock: CompetitionClock;
  /** Shows each state as it ends up, with nothing on the way. */
  readonly reducedMotion: boolean;
}

/** What the table needs from the floor it stands on. */
export interface CompetitionHost {
  /** The figure of an agent; undefined while it has none. */
  readonly figureOf: (agentId: string) => SeatedFigure | undefined;
  readonly words: BoardWords;
}

/** What the board is written in: the person's language. */
export interface BoardWords {
  readonly say: (fact: CompetitionFact) => string;
  /** A Judge by its number. */
  readonly judge: (number: number) => string;
  /** What stands in for a vote or a recommendation that is not on show. */
  readonly ballot: (status: Exclude<BallotState["status"], "shown">, strategy: Strategy) => string;
}

/** The board stands behind the Judges on tall posts: it clears their names, and those at the desk behind it. */
export const BOARD = { width: 3.1, height: 2.12, middle: 3.75, behind: 1.42 } as const;
/** How far a raised paper stands before the board. */
const BEFORE_BOARD = 0.09;
/** Where papers without a place of their own lie, from the middle of the desk. */
const SPARE = { across: 0.8, z: -0.24 } as const;
/** How high the face of somebody seated is. */
const FACE = 1.4;
const [WIDE, TALL] = [1024, 700];
const GOLD = MATERIALS.cap;
const FADED = "#b9bcc6";
/** One accent for each candidate; its number is always beside it. */
const ACCENTS = ["#6f7fd8", "#d97757", "#58b09c", "#9b7fd4", "#c8953f", "#4f8fb8"];
const accentOf = (candidate: number): string => ACCENTS[(candidate - 1) % ACCENTS.length] ?? MATERIALS.metal;

const numbered = (candidate: number, scale: number): Sprite => badge(String(candidate), "#ffffff", accentOf(candidate), scale);

const paddle = (candidate: number): Group => {
  const prop = named(`paddle:${String(candidate)}`, new Group());
  const face = at(post(0.19, 0.19, 0.03, accentOf(candidate)), 0, 0.42, 0);
  face.rotation.x = Math.PI / 2;
  prop.add(at(post(0.02, 0.026, 0.28, MATERIALS.woodDark), 0, 0.14, 0), face, at(numbered(candidate, 0.36), 0, 0.42, 0.03));
  return prop;
};

/** One large card: the choice of somebody who judges alone. */
const card = (candidate: number): Group => {
  const prop = named(`card:${String(candidate)}`, new Group());
  prop.add(at(block(0.36, 0.46, 0.02, MATERIALS.paper, 0.01), 0, 0.23, 0), at(numbered(candidate, 0.32), 0, 0.23, 0.03));
  return prop;
};

/** A card for each candidate in the order ranked, the preferred one first and highest. */
const ranking = (order: readonly number[]): Group => {
  const prop = named(`ranking:${order.join(",")}`, new Group());
  order.forEach((candidate, index) => {
    const place = at(new Group(), (index - (order.length - 1) / 2) * 0.23, 0.2 - index * 0.04, index * 0.012);
    place.add(block(0.2, 0.3, 0.015, MATERIALS.paper, 0.008), at(numbered(candidate, 0.18), 0, 0, 0.02));
    prop.add(place);
  });
  return prop;
};

const notes = (): Group => {
  const prop = named("notes", new Group());
  prop.add(block(0.26, 0.02, 0.34, MATERIALS.ink, 0.01), at(block(0.23, 0.012, 0.3, MATERIALS.paper, 0.005), 0, 0.016, 0), at(post(0.012, 0.004, 0.18, GOLD), 0.1, 0.1, 0));
  return prop;
};

const trophy = (name: string, size: number): Group => {
  const prop = named(name, new Group());
  const shine = { roughness: 0.25, metalness: 0.55 };
  prop.add(at(block(0.16, 0.05, 0.16, MATERIALS.woodDark, 0.01), 0, 0.025, 0), at(post(0.02, 0.04, 0.1, GOLD, shine), 0, 0.1, 0), at(post(0.1, 0.045, 0.15, GOLD, shine), 0, 0.22, 0));
  for (const side of [-1, 1]) prop.add(at(ball(0.03, GOLD, shine), side * 0.115, 0.24, 0));
  prop.scale.setScalar(size);
  return prop;
};

/** Something in a hand, by a key that says what it is, so it is made again only when it changes. */
interface Hold {
  readonly key: string;
  readonly make: () => Group;
}
const NOTES: Hold = { key: "notes", make: notes };
const MAGNIFIER: Hold = { key: "magnifier", make: magnifier };

const heldVote = (vote: Vote, alone: boolean): Hold => {
  if ("ranking" in vote) return { key: `ranking:${vote.ranking.join(",")}`, make: () => ranking(vote.ranking) };
  const { choice } = vote;
  return alone ? { key: `card:${String(choice)}`, make: () => card(choice) } : { key: `paddle:${String(choice)}`, make: () => paddle(choice) };
};

/** A cue before its prop is made: the moment its pose began, in shift time. */
interface Part {
  readonly pose: TablePose;
  readonly since: number;
  readonly gaze: Vector3 | null;
  readonly hold: Hold | null;
}

const middleOf = (spots: readonly Spot[], fallback: Spot): Vector3 =>
  spots.length === 0 ? new Vector3(fallback.x, 0, fallback.z) : spots.reduce<Vector3>((sum, { x, z }) => sum.add(new Vector3(x, 0, z)), new Vector3()).divideScalar(spots.length);

/** The presentation board, on its two posts. */
class Board {
  readonly group = named("board", new Group());
  readonly face: Mesh<PlaneGeometry, MeshBasicMaterial>;

  constructor() {
    this.group.add(at(block(BOARD.width + 0.12, BOARD.height + 0.12, 0.07, MATERIALS.woodDark, 0.03), 0, BOARD.middle, 0));
    for (const side of [-1, 1]) this.group.add(at(post(0.03, 0.04, BOARD.middle, MATERIALS.metal), side * (BOARD.width / 2 - 0.1), BOARD.middle / 2, -0.07));
    this.face = at(new Mesh(new PlaneGeometry(BOARD.width, BOARD.height), new MeshBasicMaterial({ color: "#ffffff" })), 0, BOARD.middle, 0.045);
    this.group.add(this.face);
  }
}

/** What the board shows; it is drawn again only when this changes. */
interface BoardView {
  readonly candidates: readonly { readonly number: number; readonly presented: boolean; readonly out: boolean }[];
  readonly presenting: number | null;
  readonly ballots: readonly { readonly judge: string; readonly mark: string | null; readonly order: readonly number[] }[];
  readonly rounds: readonly { readonly totals: readonly { readonly candidate: number; readonly votes: number }[]; readonly eliminated: number | null; readonly transfers: readonly { readonly judge: string; readonly to: number }[] }[];
  readonly result: string;
  readonly final: boolean;
}

const boardView = (state: CompetitionState, { say, judge, ballot: standing }: BoardWords): BoardView => ({
  candidates: state.candidates.map(({ number, presented, eliminated }) => ({ number, presented: presented !== null, out: eliminated !== null })),
  presenting: state.presenting,
  ballots: state.ballots.map((ballot) => {
    if (ballot.status !== BALLOTS.shown) return { judge: judge(ballot.judge), mark: standing(ballot.status, state.strategy), order: [] };
    return { judge: judge(ballot.judge), mark: null, order: "ranking" in ballot.vote ? ballot.vote.ranking : [ballot.vote.choice] };
  }),
  rounds: (state.outcome?.rounds ?? []).map(({ totals, eliminated, transfers }) => ({ totals, eliminated, transfers: transfers.map((each) => ({ judge: judge(each.judge), to: each.to })) })),
  result: resolutionFacts(state).map(say).join(" "),
  final: state.resolution.kind === "final",
});

/** A candidate's number in its colour: filled, or only its outline, and struck through once it is out. */
const drawChip = (context: CanvasRenderingContext2D, candidate: number, x: number, y: number, radius: number, filled = true, out = false): void => {
  const accent = out ? FADED : accentOf(candidate);
  context.beginPath();
  context.arc(x, y, radius, 0, Math.PI * 2);
  context.lineWidth = radius / 6;
  context.strokeStyle = accent;
  context.fillStyle = accent;
  if (filled) context.fill();
  else context.stroke();
  context.fillStyle = filled ? "#ffffff" : accent;
  context.font = `700 ${String(Math.round(radius * 1.15))}px ${FONT}`;
  context.textAlign = "center";
  context.fillText(String(candidate), x, y + radius * 0.06);
  if (!out) return;
  context.strokeStyle = MATERIALS.ink;
  context.beginPath();
  context.moveTo(x - radius, y + radius);
  context.lineTo(x + radius, y - radius);
  context.stroke();
};

const write = (context: CanvasRenderingContext2D, text: string, x: number, y: number, size: number, width?: number): void => {
  context.fillStyle = MATERIALS.ink;
  context.textAlign = "start";
  context.font = `700 ${String(Math.round(size))}px ${FONT}`;
  context.fillText(text, x, y, width);
};

const RESULT = 210;
const HEAD = 124;
/** The largest a row's words are, as the board is read from across the room. */
const LARGEST = 66;
/** Where a row's choice stands, after the name of its Judge. */
const CHOICE = 300;

/** Every Judge's ballot, one row each: whose it is, then its choice or its order. */
const drawBallots = (context: CanvasRenderingContext2D, ballots: BoardView["ballots"], width: number): void => {
  const row = Math.min(92, (TALL - RESULT - HEAD) / Math.max(1, ballots.length));
  const size = Math.min(LARGEST, row * 0.78);
  ballots.forEach(({ judge, mark, order }, index) => {
    const y = HEAD + row * (index + 0.5);
    write(context, judge, 30, y, size, CHOICE - 50);
    if (mark !== null) write(context, mark, CHOICE, y, size, width - CHOICE - 20);
    const step = Math.min(row, (width - CHOICE) / Math.max(1, order.length));
    order.forEach((candidate, place) => { drawChip(context, candidate, CHOICE + step * (place + 0.5), y, step * 0.42); });
  });
};

/** Every round side by side: each candidate's total, the one that left, and where its ballots went. */
const drawRounds = (context: CanvasRenderingContext2D, rounds: BoardView["rounds"], left: number): void => {
  const column = (WIDE - left - 20) / Math.max(1, rounds.length);
  rounds.forEach(({ totals, eliminated, transfers }, index) => {
    const x = left + column * index + 24;
    context.fillStyle = FADED;
    context.fillRect(x - 20, HEAD, 4, TALL - RESULT - HEAD);
    const row = Math.min(92, (TALL - RESULT - HEAD) / (totals.length + transfers.length));
    const radius = Math.min(row * 0.42, column * 0.2);
    totals.forEach(({ candidate, votes }, place) => {
      const y = HEAD + row * (place + 0.5);
      drawChip(context, candidate, x + radius, y, radius, true, candidate === eliminated);
      write(context, `= ${String(votes)}`, x + radius * 2.4, y, Math.min(LARGEST, row * 0.78), column - radius * 2.4 - 24);
    });
    transfers.forEach(({ judge, to }, place) => {
      const y = HEAD + row * (totals.length + place + 0.5);
      const small = Math.min(radius, row * 0.36);
      write(context, `${judge} →`, x, y, row * 0.6, column - small * 2 - 34);
      drawChip(context, to, x + column - small - 30, y, small);
    });
  });
};

/** The result in a band of its own: solid once it is final, a dashed outline while it is not. */
const drawResult = (context: CanvasRenderingContext2D, { result, final }: BoardView): void => {
  if (result === "") return;
  const top = TALL - RESULT + 8;
  context.beginPath();
  context.roundRect(16, top, WIDE - 32, RESULT - 22, 24);
  context.lineWidth = 6;
  context.fillStyle = GOLD;
  context.strokeStyle = MATERIALS.metal;
  if (final) context.fill();
  else {
    context.setLineDash([20, 14]);
    context.stroke();
    context.setLineDash([]);
  }
  context.fillStyle = MATERIALS.ink;
  context.textAlign = "center";
  context.font = `700 54px ${FONT}`;
  writeLines(context, result, WIDE / 2, top + 44, WIDE - 70, 60, 3);
};

const drawBoard = (view: BoardView) =>
  drawing(WIDE, TALL, (context) => {
    context.fillStyle = MATERIALS.paper;
    context.fillRect(0, 0, WIDE, TALL);
    context.textBaseline = "middle";
    const gap = Math.min(124, (WIDE - 80) / Math.max(1, view.candidates.length));
    view.candidates.forEach(({ number, presented, out }, index) => {
      const x = 74 + gap * index;
      drawChip(context, number, x, 60, gap * 0.4, presented, out);
      if (number !== view.presenting) return;
      context.fillStyle = GOLD;
      context.fillRect(x - gap * 0.4, 112, gap * 0.8, 9);
    });
    // The middle is left to the paper being presented.
    if (view.presenting === null) {
      const share = view.ballots.some(({ order }) => order.length > 1) ? 0.6 : 0.5;
      const half = view.rounds.length === 0 ? WIDE : WIDE * share;
      drawBallots(context, view.ballots, half);
      drawRounds(context, view.rounds, half);
    }
    drawResult(context, view);
  });

interface CandidatePaper {
  readonly group: Group;
  readonly sheet: Solid;
}

const makePaper = (candidate: number): CandidatePaper => {
  const group = named(`paper:${String(candidate)}`, new Group());
  const sheet = block(0.34, 0.015, 0.44, MATERIALS.paper, 0.005);
  group.add(sheet, at(numbered(candidate, 0.26), 0, 0.1, 0));
  return { group, sheet };
};

const smooth = (share: number): number => share * share * (3 - 2 * share);

/**
 * An item's desk while its candidates are judged: the board and the numbered papers brought to it, and
 * the cues of everyone seated there. The desk and the figures stay their owner's: it only tells the
 * figures what to do. `group` holds world coordinates. What it shows follows from its input alone, so
 * one instant always gives one picture.
 */
export class CompetitionTable {
  readonly group = new Group();
  readonly #board = new Board();
  readonly #papers = new Map<number, CandidatePaper>();
  readonly #props = new Map<string, { readonly key: string; readonly object: Group }>();
  /** Everyone given a cue by the last picture. */
  #seated = new Set<string>();
  #drawn = "";
  #shared: Group | null = null;

  constructor(private readonly host: CompetitionHost) {
    this.group.add(this.#board.group);
  }

  /** Shows one instant, and gives the state it shows. */
  show(input: CompetitionInput): CompetitionState {
    const state = competitionAt(input.record, input.clock);
    at(this.#board.group, input.desk.x, 0, input.desk.z - BOARD.behind);
    this.#draw(this.#board.face, state);
    this.#layPapers(input, state);
    this.#shareTrophy(input, state);
    this.#direct(input, state);
    return state;
  }

  /** Empties every hand and frees all it made. The figures stay. */
  dispose(): void {
    this.#release([...this.#seated]);
    this.#seated.clear();
    for (const { object } of this.#props.values()) discard(object);
    this.#props.clear();
    discard(this.group);
    this.group.clear();
    this.#papers.clear();
    this.#shared = null;
  }

  #draw(face: Board["face"], state: CompetitionState): void {
    const view = boardView(state, this.host.words);
    const shown = JSON.stringify(view);
    if (shown === this.#drawn) return;
    this.#drawn = shown;
    face.material.map?.dispose();
    face.material.map = drawBoard(view);
    face.material.needsUpdate = true;
  }

  /** Lays each candidate's paper before its Builder, or holds it up on the board while it is presented. */
  #layPapers({ desk, papers, clock, reducedMotion }: CompetitionInput, state: CompetitionState): void {
    for (const [number, { group }] of this.#papers) {
      if (state.candidates.some((candidate) => candidate.number === number)) continue;
      discard(group);
      this.#papers.delete(number);
    }
    const taken = state.resolution.kind === "final" ? sharersOf(state.resolution.choice) : [];
    state.candidates.forEach((candidate, index) => {
      const { number } = candidate;
      let paper = this.#papers.get(number);
      if (paper === undefined) {
        paper = makePaper(number);
        this.#papers.set(number, paper);
        this.group.add(paper.group);
      }
      const { x, z } = papers.get(number) ?? { x: desk.x + ((index + 0.5) / state.candidates.length - 0.5) * desk.width * SPARE.across, z: desk.z + SPARE.z };
      const raised = this.#raised(candidate, state, clock, reducedMotion);
      const toBoard = (from: number, to: number): number => MathUtils.lerp(from, to, raised);
      at(paper.group, toBoard(x, desk.x), toBoard(PAPER.y, BOARD.middle), toBoard(z, desk.z - BOARD.behind + BEFORE_BOARD));
      paper.group.rotation.x = (raised * Math.PI) / 2;
      paper.group.scale.setScalar(1 + raised * 1.1);
      const plain = candidate.eliminated === null ? MATERIALS.paper : FADED;
      paper.sheet.material.color.set(taken.includes(number) ? GOLD : plain);
    });
  }

  /** How far a paper is up on the board: 0 on the table, 1 on the board. */
  #raised({ number, presented }: CandidateState, { presenting }: CompetitionState, { at: now, gesture }: CompetitionClock, reducedMotion: boolean): number {
    if (presented === null) return 0;
    if (reducedMotion) return number === presenting ? 1 : 0;
    const share = (since: number): number => smooth(Math.min(1, Math.max(0, (now - since) / gesture)));
    return share(presented.from) - share(presented.to);
  }

  /** A combined result has one trophy on the table, for everyone whose work is in it. */
  #shareTrophy({ desk, clock, reducedMotion }: CompetitionInput, { resolution }: CompetitionState): void {
    if (resolution.kind !== "final" || sharersOf(resolution.choice).length < 2) {
      if (this.#shared !== null) discard(this.#shared);
      this.#shared = null;
      return;
    }
    if (this.#shared === null) {
      this.#shared = trophy("trophy:shared", 1);
      this.group.add(this.#shared);
    }
    at(this.#shared, desk.x, DESK.top, desk.z);
    const grown = reducedMotion ? 1 : smooth(Math.min(1, (clock.at - resolution.since) / clock.gesture));
    this.#shared.scale.setScalar(Math.max(0.01, grown * 1.5));
  }

  /** Gives everyone at the table its cue, and lets go of whoever has left it. */
  #direct(input: CompetitionInput, state: CompetitionState): void {
    const { clock, reducedMotion } = input;
    const parts = this.#partsOf(input, state);
    this.#release([...this.#seated].filter((agentId) => !parts.has(agentId)));
    this.#seated = new Set(parts.keys());
    for (const [agentId, { pose, since, gaze, hold }] of parts) {
      const before = this.#props.get(agentId);
      const prop = this.#take(agentId, hold);
      this.host.figureOf(agentId)?.act({ pose, held: reducedMotion ? 1 : Math.max(0, clock.at - since) / clock.gesture, gaze, prop });
      if (before !== undefined && before.object !== prop) discard(before.object);
    }
  }

  #take(agentId: string, hold: Hold | null): Group | null {
    const before = this.#props.get(agentId);
    if (before !== undefined && before.key === hold?.key) return before.object;
    this.#props.delete(agentId);
    if (hold === null) return null;
    const object = hold.make();
    this.#props.set(agentId, { key: hold.key, object });
    return object;
  }

  #release(agentIds: readonly string[]): void {
    for (const agentId of agentIds) {
      this.host.figureOf(agentId)?.act(null);
      const held = this.#props.get(agentId);
      if (held !== undefined) discard(held.object);
      this.#props.delete(agentId);
    }
  }

  #partsOf({ desk, builders, judges, papers, clock }: CompetitionInput, state: CompetitionState): ReadonlyMap<string, Part> {
    const presenter = builders.filter(({ candidate }) => candidate === state.presenting);
    const sights: Sights = {
      since: state.since ?? clock.at,
      papers: middleOf([...papers.values()], desk).setY(PAPER.y),
      speaker: middleOf((presenter.length > 0 ? presenter : builders).map(({ seat }) => seat), desk).setY(FACE),
      board: new Vector3(desk.x, BOARD.middle, desk.z - BOARD.behind),
      judges: middleOf(judges.map(({ seat }) => seat), desk).setY(FACE),
    };
    const parts = new Map<string, Part>();
    for (const { agentId, judge, expression } of judges) {
      const ballot = state.ballots.find((one) => one.judge === judge);
      parts.set(agentId, judgePart(state, ballot, expression, sights));
    }
    const leading = new Set(state.resolution.kind === "final" ? sharersOf(state.resolution.choice) : [state.presenting]);
    // Whoever built several candidates acts for the one that matters now.
    for (const { agentId, candidate } of builders) if (!parts.has(agentId) || leading.has(candidate)) parts.set(agentId, builderPart(state, candidate, sights));
    return parts;
  }
}

/** Where the people at the table look, and when the last thing happened there. */
interface Sights {
  readonly since: number;
  readonly papers: Vector3;
  /** The face of whoever presents, or the middle of the Builders. */
  readonly speaker: Vector3;
  readonly board: Vector3;
  readonly judges: Vector3;
}

/** A Judge stays neutral until the votes are open, and shows only the vote that was recorded. */
const judgePart = (state: CompetitionState, ballot: BallotState | undefined, expression: Expression | null, { since, speaker, papers }: Sights): Part => {
  const { resolution, phase } = state;
  if (resolution.kind === "final") {
    const pleased = expression === EXPRESSIONS.cheerful && resolution.choice.winner !== null;
    return { pose: pleased ? TABLE_POSES.applaud : TABLE_POSES.listen, since: resolution.since, gaze: speaker, hold: null };
  }
  if (phase === PHASES.presenting) return { pose: TABLE_POSES.note, since, gaze: speaker, hold: NOTES };
  if (ballot?.status === BALLOTS.shown) return { pose: TABLE_POSES.vote, since: ballot.since, gaze: null, hold: heldVote(ballot.vote, state.ballots.length === 1) };
  if (phase === PHASES.gathering || ballot?.status === BALLOTS.sealed || ballot?.status === BALLOTS.leftOut) return { pose: TABLE_POSES.listen, since, gaze: speaker, hold: null };
  return { pose: TABLE_POSES.examine, since, gaze: papers, hold: expression === EXPRESSIONS.inspector ? MAGNIFIER : null };
};

/** A Builder presents its candidate in its turn, and takes the final verdict in good spirit. */
const builderPart = ({ resolution, presenting, candidates }: CompetitionState, candidate: number, { since, board, judges }: Sights): Part => {
  if (resolution.kind === "final") {
    const sharers = sharersOf(resolution.choice);
    const { since: decided } = resolution;
    if (sharers.includes(candidate)) return { pose: TABLE_POSES.celebrate, since: decided, gaze: null, hold: sharers.length === 1 ? { key: "trophy", make: () => trophy(`trophy:${String(candidate)}`, 0.9) } : null };
    // The others take turns at it, so the table does not move as one.
    const applauds = sharers.length > 0 && candidates.filter(({ number }) => !sharers.includes(number)).findIndex(({ number }) => number === candidate) % 2 === 0;
    return { pose: applauds ? TABLE_POSES.applaud : TABLE_POSES.shrug, since: decided, gaze: board, hold: null };
  }
  if (presenting === candidate) return { pose: TABLE_POSES.present, since, gaze: judges, hold: null };
  return { pose: TABLE_POSES.listen, since, gaze: presenting === null ? judges : board, hold: null };
};
