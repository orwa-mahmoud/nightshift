import { Group, Mesh, MeshBasicMaterial, MeshStandardMaterial, type Object3D, PlaneGeometry, Sprite, Vector3 } from "three";
import { BALLOTS, type BallotState, type CandidateState, type CompetitionClock, type CompetitionFact, type CompetitionRecord, type CompetitionState, competitionAt, PHASES, resolutionFacts, sharersOf, type Vote } from "./competition-state";
import { MATERIALS } from "./palette";
import { POSES } from "./robot";
import { at, badge, ball, block, drawing, FONT, post, type Solid, writeLines } from "./shapes";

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
  act(cue: Cue): void;
}

/** How a character shows while it judges; it changes no vote and no result. */
export const CHARACTER_HINTS = { inspector: "inspector", cheerful: "cheerful" } as const;
export type CharacterHint = (typeof CHARACTER_HINTS)[keyof typeof CHARACTER_HINTS];

/** A place on the floor of the room. */
export interface FloorSpot {
  readonly x: number;
  readonly z: number;
}

/** One item's competition and who sits at its desk, at one instant of the shift. */
export interface CompetitionInput {
  readonly desk: FloorSpot;
  /** Where the presentation board stands and which way it faces; null for the end of the table. */
  readonly board: (FloorSpot & { readonly facing: number }) | null;
  /** The Builders at the desk, each with the candidate it built. A candidate whose Builder has left has no entry. */
  readonly builders: readonly { readonly agentId: string; readonly candidate: number; readonly seat: FloorSpot }[];
  /** The Judges at the desk, each with its number in the records. */
  readonly judges: readonly { readonly agentId: string; readonly judge: number; readonly seat: FloorSpot; readonly character: CharacterHint | null }[];
  readonly record: CompetitionRecord;
  readonly clock: CompetitionClock;
  /** Shows each state as it ends up, with nothing on the way. */
  readonly reducedMotion: boolean;
}

/** What the table needs from the floor it stands on. */
export interface CompetitionHost {
  /** The figure of an agent; undefined while it has none. */
  readonly figureOf: (agentId: string) => SeatedFigure | undefined;
  /** A fact in the person's language. */
  readonly say: (fact: CompetitionFact) => string;
}

const HEIGHT = 0.9;
const ON_TABLE = HEIGHT + 0.05;
/** Room between a seat and the table's edge, and the least the table measures from its middle. */
const CLEARANCE = 0.5;
const LEAST = { across: 1.3, deep: 0.5 } as const;
const BOARD = { width: 2.4, height: 1.5, middle: 1.75, aside: 1.35 } as const;
const [WIDE, TALL] = [1024, 640];
const GOLD = MATERIALS.cap;
const FADED = "#b9bcc6";
/** One accent for each candidate; its number is always beside it. */
const ACCENTS = ["#6f7fd8", "#d97757", "#58b09c", "#9b7fd4", "#c8953f", "#4f8fb8"];
const accentOf = (candidate: number): string => ACCENTS[(candidate - 1) % ACCENTS.length] ?? MATERIALS.metal;

const isMesh = (node: Object3D): node is Mesh => node instanceof Mesh;

/** Takes a part away and frees what it holds on the graphics card. */
const discard = (root: Object3D): void => {
  root.removeFromParent();
  root.traverse((node) => {
    if (node instanceof Sprite) {
      node.material.map?.dispose();
      node.material.dispose();
    } else if (isMesh(node)) {
      node.geometry.dispose();
      for (const material of Array.isArray(node.material) ? node.material : [node.material]) {
        if (material instanceof MeshBasicMaterial || material instanceof MeshStandardMaterial) material.map?.dispose();
        material.dispose();
      }
    }
  });
};

const named = <T extends Object3D>(name: string, shape: T): T => {
  shape.name = name;
  return shape;
};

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

const magnifier = (): Group => {
  const prop = named("magnifier", new Group());
  const rim = at(post(0.12, 0.12, 0.025, MATERIALS.metal), 0, 0.3, 0);
  const glass = at(post(0.1, 0.1, 0.03, "#cfeaf5", { transparent: true, opacity: 0.55 }), 0, 0.3, 0);
  rim.rotation.x = Math.PI / 2;
  glass.rotation.x = Math.PI / 2;
  prop.add(at(post(0.02, 0.026, 0.2, MATERIALS.woodDark), 0, 0.1, 0), rim, glass);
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

/** The table's measures, in its own frame: the Builders sit on its near side, the Judges across from them. */
interface Layout {
  readonly turn: number;
  /** Half its width and half its depth. */
  readonly across: number;
  readonly deep: number;
  readonly board: Vector3;
  readonly boardTurn: number;
}

const UP = new Vector3(0, 1, 0);

const middleOf = (seats: readonly FloorSpot[], fallback: FloorSpot): Vector3 =>
  seats.length === 0 ? new Vector3(fallback.x, 0, fallback.z) : seats.reduce<Vector3>((sum, { x, z }) => sum.add(new Vector3(x, 0, z)), new Vector3()).divideScalar(seats.length);

/** A place in the room, in the frame of a table that stands at `desk` and is turned. */
const inFrame = ({ x, z }: FloorSpot, desk: FloorSpot, turn: number): Vector3 => new Vector3(x - desk.x, 0, z - desk.z).applyAxisAngle(UP, -turn);

const layoutOf = ({ desk, board, builders, judges }: CompetitionInput): Layout => {
  const [near, far] = [builders.map(({ seat }) => seat), judges.map(({ seat }) => seat)];
  const between = middleOf(near, desk).sub(middleOf(far, desk));
  const turn = between.lengthSq() < 1e-6 ? 0 : Math.atan2(between.x, between.z);
  const seats = [...near, ...far].map((seat) => inFrame(seat, desk, turn));
  const across = Math.max(LEAST.across, ...seats.map(({ x }) => Math.abs(x) + CLEARANCE));
  const deep = Math.max(LEAST.deep, Math.min(...seats.map(({ z }) => Math.abs(z)), LEAST.deep + CLEARANCE * 2) - CLEARANCE);
  return board === null
    ? { turn, across, deep, board: new Vector3(-across - BOARD.aside, 0, 0), boardTurn: Math.PI / 4 }
    : { turn, across, deep, board: inFrame(board, desk, turn), boardTurn: board.facing - turn };
};

/** The table itself: its top, its legs, and the board at its end. */
class Furniture {
  readonly group = new Group();
  readonly face: Mesh<PlaneGeometry, MeshBasicMaterial>;

  constructor({ turn, across, deep, board, boardTurn }: Layout) {
    this.group.rotation.y = turn;
    this.group.add(named("table", at(block(across * 2, 0.08, deep * 2, MATERIALS.wood, 0.04), 0, HEIGHT, 0)));
    for (const x of [-1, 1]) for (const z of [-1, 1]) this.group.add(at(post(0.045, 0.06, HEIGHT - 0.04, MATERIALS.woodDark), x * (across - 0.16), (HEIGHT - 0.04) / 2, z * (deep - 0.14)));
    const stand = named("board", at(new Group(), board.x, 0, board.z));
    stand.rotation.y = boardTurn;
    stand.add(at(block(BOARD.width + 0.12, BOARD.height + 0.12, 0.07, MATERIALS.woodDark, 0.03), 0, BOARD.middle, 0));
    for (const side of [-1, 1]) stand.add(at(post(0.03, 0.04, BOARD.middle, MATERIALS.metal), side * (BOARD.width / 2 - 0.2), BOARD.middle / 2, -0.07));
    this.face = at(new Mesh(new PlaneGeometry(BOARD.width, BOARD.height), new MeshBasicMaterial({ color: "#ffffff" })), 0, BOARD.middle, 0.045);
    stand.add(this.face);
    this.group.add(stand);
  }
}

/** What the board shows; it is drawn again only when this changes. */
interface BoardView {
  readonly candidates: readonly { readonly number: number; readonly presented: boolean; readonly out: boolean }[];
  readonly presenting: number | null;
  readonly ballots: readonly { readonly judge: number; readonly mark: string | null; readonly order: readonly number[] }[];
  readonly rounds: readonly { readonly totals: readonly { readonly candidate: number; readonly votes: number }[]; readonly eliminated: number | null; readonly transfers: readonly { readonly judge: number; readonly to: number }[] }[];
  readonly result: string;
  readonly final: boolean;
}

/** What stands in for a vote that is not on show. */
const MARKS: Readonly<Record<Exclude<BallotState["status"], "shown">, string>> = { none: "–", sealed: "✉", stale: "↻", invalid: "✕" };

const boardView = (state: CompetitionState, say: CompetitionHost["say"]): BoardView => ({
  candidates: state.candidates.map(({ number, presented, eliminated }) => ({ number, presented: presented !== null, out: eliminated !== null })),
  presenting: state.presenting,
  ballots: state.ballots.map((ballot) => {
    if (ballot.status !== BALLOTS.shown) return { judge: ballot.judge, mark: MARKS[ballot.status], order: [] };
    return { judge: ballot.judge, mark: null, order: "ranking" in ballot.vote ? ballot.vote.ranking : [ballot.vote.choice] };
  }),
  rounds: state.outcome?.rounds ?? [],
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

const RESULT = 170;
const HEAD = 120;

/** Every Judge's ballot, one row each: its number, then its choice or its order. */
const drawBallots = (context: CanvasRenderingContext2D, ballots: BoardView["ballots"], width: number): void => {
  const row = Math.min(76, (TALL - RESULT - HEAD) / Math.max(1, ballots.length));
  ballots.forEach(({ judge, mark, order }, index) => {
    const y = HEAD + row * (index + 0.5);
    write(context, `⚖ ${String(judge)}`, 30, y, row * 0.5, 100);
    if (mark !== null) write(context, mark, 150, y, row * 0.5);
    const step = Math.min(row, (width - 170) / Math.max(1, order.length));
    order.forEach((candidate, place) => { drawChip(context, candidate, 170 + step * place, y, step * 0.4); });
  });
};

/** Every round side by side: each candidate's total, the one that left, and where its ballots went. */
const drawRounds = (context: CanvasRenderingContext2D, rounds: BoardView["rounds"], left: number): void => {
  const column = (WIDE - left - 20) / Math.max(1, rounds.length);
  rounds.forEach(({ totals, eliminated, transfers }, index) => {
    const x = left + column * index;
    context.fillStyle = FADED;
    context.fillRect(x - 16, HEAD, 3, TALL - RESULT - HEAD);
    const row = Math.min(62, (TALL - RESULT - HEAD) / (totals.length + transfers.length));
    totals.forEach(({ candidate, votes }, place) => {
      const y = HEAD + row * (place + 0.5);
      drawChip(context, candidate, x + row * 0.5, y, row * 0.38, true, candidate === eliminated);
      write(context, String(votes), x + row * 1.15, y, row * 0.62);
    });
    transfers.forEach(({ judge, to }, place) => {
      const y = HEAD + row * (totals.length + place + 0.5);
      write(context, `⚖ ${String(judge)} →`, x + 4, y, row * 0.42, column - row);
      drawChip(context, to, x + row * 2.4, y, row * 0.32);
    });
  });
};

/** The result in a band of its own: solid once it is final, a dashed outline while it is not. */
const drawResult = (context: CanvasRenderingContext2D, { result, final }: BoardView): void => {
  if (result === "") return;
  const top = TALL - RESULT + 10;
  context.beginPath();
  context.roundRect(20, top, WIDE - 40, RESULT - 30, 24);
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
  context.font = `600 36px ${FONT}`;
  writeLines(context, result, WIDE / 2, top + 30, WIDE - 90, 42, 3);
};

const drawBoard = (view: BoardView) =>
  drawing(WIDE, TALL, (context) => {
    context.fillStyle = MATERIALS.paper;
    context.fillRect(0, 0, WIDE, TALL);
    context.textBaseline = "middle";
    const gap = Math.min(110, (WIDE - 80) / Math.max(1, view.candidates.length));
    view.candidates.forEach(({ number, presented, out }, index) => {
      const x = 70 + gap * index;
      drawChip(context, number, x, 58, gap * 0.36, presented, out);
      if (number !== view.presenting) return;
      context.fillStyle = GOLD;
      context.fillRect(x - gap * 0.36, 106, gap * 0.72, 8);
    });
    // The middle is left to the paper being presented.
    if (view.presenting === null) {
      const half = view.rounds.length === 0 ? WIDE : WIDE * 0.42;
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
 * An item's desk while its candidates are judged: the table, the board and the numbered papers on
 * it, and the cues of everyone seated there. What it shows follows from its input alone, so one
 * instant always gives one picture. Its figures stay their owner's: it only tells them what to do.
 */
export class CompetitionTable {
  readonly group = new Group();
  readonly #papers = new Map<number, CandidatePaper>();
  readonly #props = new Map<string, { readonly key: string; readonly object: Group }>();
  /** Everyone given a cue by the last picture. */
  #seated = new Set<string>();
  #furniture: Furniture | null = null;
  #layout = "";
  #board = "";
  #shared: Group | null = null;

  constructor(private readonly host: CompetitionHost) {}

  /** Shows one instant, and gives the state it shows. */
  show(input: CompetitionInput): CompetitionState {
    const state = competitionAt(input.record, input.clock);
    const layout = layoutOf(input);
    this.group.position.set(input.desk.x, 0, input.desk.z);
    const furniture = this.#furnish(layout);
    this.#draw(furniture.face, state);
    this.#layPapers(input, state, layout, furniture.group);
    this.#shareTrophy(input, state, furniture.group);
    this.#direct(input, state, layout);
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
    this.#furniture = null;
    this.#shared = null;
    this.#layout = "";
    this.#board = "";
  }

  /** The table for the seats there are; a new one only when they change. */
  #furnish(layout: Layout): Furniture {
    const shape = JSON.stringify(layout);
    if (this.#furniture !== null && shape === this.#layout) return this.#furniture;
    if (this.#furniture !== null) discard(this.#furniture.group);
    this.#papers.clear();
    this.#shared = null;
    this.#board = "";
    this.#layout = shape;
    this.#furniture = new Furniture(layout);
    this.group.add(this.#furniture.group);
    return this.#furniture;
  }

  #draw(face: Furniture["face"], state: CompetitionState): void {
    const view = boardView(state, this.host.say);
    const shown = JSON.stringify(view);
    if (shown === this.#board) return;
    this.#board = shown;
    face.material.map?.dispose();
    face.material.map = drawBoard(view);
    face.material.needsUpdate = true;
  }

  /** Lays each candidate's paper before its Builder, or holds it up on the board while it is presented. */
  #layPapers({ desk, builders, clock, reducedMotion }: CompetitionInput, state: CompetitionState, { turn, across, deep, board, boardTurn }: Layout, table: Group): void {
    for (const [number, { group }] of this.#papers) {
      if (state.candidates.some((candidate) => candidate.number === number)) continue;
      discard(group);
      this.#papers.delete(number);
    }
    const taken = state.resolution.kind === "final" ? sharersOf(state.resolution.choice) : [];
    const onBoard = new Vector3(0, BOARD.middle, 0.09).applyAxisAngle(UP, boardTurn).add(board);
    state.candidates.forEach((candidate, index) => {
      const { number } = candidate;
      let paper = this.#papers.get(number);
      if (paper === undefined) {
        paper = makePaper(number);
        this.#papers.set(number, paper);
        table.add(paper.group);
      }
      const builder = builders.find((one) => one.candidate === number);
      const x = builder === undefined ? ((index + 0.5) / state.candidates.length - 0.5) * across * 1.6 : inFrame(builder.seat, desk, turn).x;
      const raised = this.#raised(candidate, state, clock, reducedMotion);
      paper.group.position.set(x, ON_TABLE, deep - 0.3).lerp(onBoard, raised);
      paper.group.rotation.set((raised * Math.PI) / 2, raised * boardTurn, 0, "YXZ");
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
  #shareTrophy({ clock, reducedMotion }: CompetitionInput, { resolution }: CompetitionState, table: Group): void {
    if (resolution.kind !== "final" || sharersOf(resolution.choice).length < 2) {
      if (this.#shared !== null) discard(this.#shared);
      this.#shared = null;
      return;
    }
    if (this.#shared === null) {
      this.#shared = at(trophy("trophy:shared", 1), 0, ON_TABLE, 0);
      table.add(this.#shared);
    }
    const grown = reducedMotion ? 1 : smooth(Math.min(1, (clock.at - resolution.since) / clock.gesture));
    this.#shared.scale.setScalar(Math.max(0.01, grown * 1.5));
  }

  /** Gives everyone at the table its cue, and lets go of whoever has left it. */
  #direct(input: CompetitionInput, state: CompetitionState, layout: Layout): void {
    const { clock, reducedMotion } = input;
    const parts = this.#partsOf(input, state, layout);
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
      this.host.figureOf(agentId)?.act({ pose: TABLE_POSES.listen, held: 1, gaze: null, prop: null });
      const held = this.#props.get(agentId);
      if (held !== undefined) discard(held.object);
      this.#props.delete(agentId);
    }
  }

  #partsOf(input: CompetitionInput, state: CompetitionState, { turn, board, deep }: Layout): ReadonlyMap<string, Part> {
    const { desk, builders, judges, clock } = input;
    const inRoom = (place: Vector3): Vector3 => place.applyAxisAngle(UP, turn).add(new Vector3(desk.x, 0, desk.z));
    const sights: Sights = {
      since: state.since ?? clock.at,
      board: inRoom(new Vector3(board.x, BOARD.middle, board.z)),
      papers: inRoom(new Vector3(0, ON_TABLE, deep - 0.3)),
      judges: middleOf(judges.map(({ seat }) => seat), desk).setY(1.1),
    };
    const parts = new Map<string, Part>();
    for (const { agentId, judge, character } of judges) {
      const ballot = state.ballots.find((one) => one.judge === judge);
      parts.set(agentId, judgePart(state, ballot, character, sights));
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
  readonly board: Vector3;
  readonly papers: Vector3;
  readonly judges: Vector3;
}

/** A Judge stays neutral until the votes are open, and shows only the vote that was recorded. */
const judgePart = (state: CompetitionState, ballot: BallotState | undefined, character: CharacterHint | null, { since, board, papers }: Sights): Part => {
  const { resolution, phase } = state;
  if (resolution.kind === "final") {
    const pleased = character === CHARACTER_HINTS.cheerful && resolution.choice.winner !== null;
    return { pose: pleased ? TABLE_POSES.applaud : TABLE_POSES.listen, since: resolution.since, gaze: board, hold: null };
  }
  if (phase === PHASES.presenting) return { pose: TABLE_POSES.note, since, gaze: board, hold: NOTES };
  if (ballot?.status === BALLOTS.shown) return { pose: TABLE_POSES.vote, since: ballot.since, gaze: null, hold: heldVote(ballot.vote, state.ballots.length === 1) };
  if (phase === PHASES.gathering || ballot?.status === BALLOTS.sealed) return { pose: TABLE_POSES.listen, since, gaze: board, hold: null };
  return { pose: TABLE_POSES.examine, since, gaze: papers, hold: character === CHARACTER_HINTS.inspector ? MAGNIFIER : null };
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
