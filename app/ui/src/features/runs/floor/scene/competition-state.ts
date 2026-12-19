/** How a competition's winner is found, by the key its record writes. */
export const STRATEGIES = { coordinator: "coordinator", majority: "majority", ranked: "ranked" } as const;
export type Strategy = (typeof STRATEGIES)[keyof typeof STRATEGIES];

/** A single choice, or every candidate with the preferred one first. */
export type Vote = { readonly choice: number } | { readonly ranking: readonly number[] };

/** What a candidate's work stands at: each repository or file, and its revision there. */
export type Revisions = Readonly<Record<string, string>>;

/** A ballot as the competition's record holds it, without its time, which its step has. */
export type Ballot = Vote & {
  readonly judge: number;
  /** The candidates the Judge examined, at the revisions it read. */
  readonly examined: readonly { readonly number: number; readonly revisions: Revisions }[];
};

export const FINDINGS = { won: "won", noMajority: "no-majority", tiedLast: "tied-last", noValidBallots: "no-valid-ballots", notPutToVote: "not-put-to-vote" } as const;
export type Finding = (typeof FINDINGS)[keyof typeof FINDINGS];
export const AUTHORITIES = { verdict: "verdict", coordinator: "coordinator", owner: "owner" } as const;
export type Authority = (typeof AUTHORITIES)[keyof typeof AUTHORITIES];

export interface Round {
  readonly totals: readonly { readonly candidate: number; readonly votes: number }[];
  readonly eliminated: number | null;
  readonly transfers: readonly { readonly judge: number; readonly to: number }[];
}

/** What the count of the ballots came to, as the competition's record holds it. */
export interface Outcome {
  readonly finding: Finding;
  readonly winner: number | null;
  readonly tied: readonly number[];
  readonly authority: Authority;
  readonly needed: number | null;
  readonly rounds: readonly Round[];
  readonly missing: readonly number[];
  /** Ballots that do not count, each by its place among the recorded ballots, from 0. */
  readonly setAside: readonly { readonly ballot: number; readonly judge: number; readonly reason: string; readonly candidates: readonly number[] }[];
}

export const DECIDERS = { vote: "vote", coordinator: "coordinator", owner: "owner" } as const;
export type Decider = (typeof DECIDERS)[keyof typeof DECIDERS];

/** A result somebody named: the candidate taken, null for none, and the others whose parts are combined into it. */
export interface Choice {
  readonly by: Decider;
  readonly winner: number | null;
  readonly parts: readonly number[];
}

/** A result not yet final: what the vote favors, or what the Coordinator puts forward. */
export interface Recommendation extends Choice {
  readonly by: Exclude<Decider, "owner">;
}

/**
 * One recorded moment of a competition, at its shift time in milliseconds.
 *
 * - `presented`: the candidate was put before the Judges, at these revisions.
 * - `revised`: its work changed, so it has to be presented and voted on again.
 * - `withdrawn`: it is no longer eligible.
 * - `ballot`: a Judge's vote was recorded.
 * - `counted`: the ballots recorded so far were counted.
 * - `recommended`: the Coordinator put a result before the owner.
 * - `verdict`: the final verdict. Only this one settles the competition.
 */
export type CompetitionStep = { readonly at: number } & (
  | { readonly kind: "presented"; readonly candidate: number; readonly revisions: Revisions }
  | { readonly kind: "revised"; readonly candidate: number; readonly revisions: Revisions }
  | { readonly kind: "withdrawn"; readonly candidate: number }
  | { readonly kind: "ballot"; readonly ballot: Ballot }
  | { readonly kind: "counted"; readonly outcome: Outcome }
  | { readonly kind: "recommended"; readonly choice: Recommendation }
  | { readonly kind: "verdict"; readonly choice: Choice }
);

/** The records of one item's competition. */
export interface CompetitionRecord {
  readonly strategy: Strategy;
  /** Every candidate by number, and the shift time it joined the competition. */
  readonly candidates: readonly { readonly number: number; readonly since: number }[];
  /** The number of every assigned Judge, whether or not it votes. */
  readonly judges: readonly number[];
  /** Every step once, in the order recorded. */
  readonly steps: readonly CompetitionStep[];
}

/** The moment shown. */
export interface CompetitionClock {
  /** The shift time, in milliseconds. */
  readonly at: number;
  /** How much shift time one gesture takes: more while a replay plays faster than the shift ran. */
  readonly gesture: number;
}

/** How many gestures a presentation lasts, unless something else is recorded first. */
const PRESENTATION = 6;

export const PHASES = { gathering: "gathering", presenting: "presenting", judging: "judging", settled: "settled" } as const;
export type Phase = (typeof PHASES)[keyof typeof PHASES];

export interface CandidateState {
  readonly number: number;
  /** When its current revision was put before the Judges, and until when; null while it was not. */
  readonly presented: { readonly from: number; readonly to: number } | null;
  /** The round of the count it left after, from 1; null while it is in. */
  readonly eliminated: number | null;
}

export const BALLOTS = { none: "none", sealed: "sealed", shown: "shown", stale: "stale", invalid: "invalid" } as const;
export type BallotStatus = (typeof BALLOTS)[keyof typeof BALLOTS];

/** Where one Judge's vote stands. Only a shown one says what it is. */
export type BallotState = { readonly judge: number } & (
  | { readonly status: typeof BALLOTS.shown; readonly vote: Vote; readonly since: number }
  | { readonly status: Exclude<BallotStatus, "shown"> }
);

/** The result as it stands: still open, waiting for whoever has the final say, or final. */
export type Resolution =
  | { readonly kind: "open" }
  | { readonly kind: "pending"; readonly on: Decider; readonly recommended: Recommendation | null }
  | { readonly kind: "final"; readonly choice: Choice; readonly since: number };

/** A competition at one moment. */
export interface CompetitionState {
  readonly phase: Phase;
  readonly strategy: Strategy;
  /** The eligible candidates, by number. */
  readonly candidates: readonly CandidateState[];
  /** The candidate being presented. */
  readonly presenting: number | null;
  /** Whether the votes are open to see: every eligible candidate has been presented. */
  readonly revealed: boolean;
  readonly ballots: readonly BallotState[];
  /** The count of the ballots on show; null before it, and once a ballot or a revision came after it. */
  readonly outcome: Outcome | null;
  readonly resolution: Resolution;
  /** When the last thing was recorded; null before the first. */
  readonly since: number | null;
}

type StepOf<K extends CompetitionStep["kind"]> = Extract<CompetitionStep, { readonly kind: K }>;
type Placed<T> = T & { readonly place: number };
const isOf = <K extends CompetitionStep["kind"]>(...kinds: readonly K[]) => (step: Placed<CompetitionStep>): step is Placed<StepOf<K>> => kinds.some((kind) => kind === step.kind);

const sameRevisions = (left: Revisions, right: Revisions): boolean => {
  const places = Object.keys(left);
  return places.length === Object.keys(right).length && places.every((place) => left[place] === right[place]);
};

/** The candidates on offer after the steps so far, and the last step that changed them. */
const offerOf = (record: CompetitionRecord, past: readonly Placed<CompetitionStep>[], at: number) => {
  const offer = new Map<number, Revisions | null>(record.candidates.filter((candidate) => candidate.since <= at).map(({ number }) => [number, null]));
  let changed = -1;
  for (const step of past) {
    if (step.kind === "withdrawn") {
      offer.delete(step.candidate);
      changed = step.place;
    } else if (step.kind === "revised" || step.kind === "presented") {
      const before = offer.get(step.candidate);
      if (before === undefined || (before !== null && sameRevisions(before, step.revisions))) continue;
      offer.set(step.candidate, step.revisions);
      changed = step.place;
    }
  }
  return { offer, changed };
};

/** Whether a ballot was cast on other candidates or revisions than those on offer. */
const isStale = (ballot: Ballot, offer: ReadonlyMap<number, Revisions | null>): boolean =>
  ballot.examined.length !== offer.size ||
  ballot.examined.some(({ number, revisions }) => {
    const offered = offer.get(number);
    return offered === undefined || (offered !== null && !sameRevisions(revisions, offered));
  });

/** The time a candidate's current revision was presented; the next thing recorded cuts it short. */
const presentationOf = (number: number, past: readonly Placed<CompetitionStep>[], gesture: number): CandidateState["presented"] => {
  const index = past.findLastIndex((step) => (step.kind === "presented" || step.kind === "revised") && step.candidate === number);
  const step = past[index];
  if (step?.kind !== "presented") return null;
  return { from: step.at, to: Math.min(step.at + PRESENTATION * gesture, past[index + 1]?.at ?? Infinity) };
};

/** What a Judge's ballots came to: the latest that counts, or why none does. */
const ballotOf = (judge: number, cast: readonly (StepOf<"ballot"> & { readonly refused: "stale" | "invalid" | null })[], revealedAt: number | null): BallotState => {
  const own = cast.filter((step) => step.ballot.judge === judge);
  const standing = own.findLast((step) => step.refused === null);
  if (standing === undefined) return { judge, status: own.at(-1)?.refused ?? BALLOTS.none };
  if (revealedAt === null) return { judge, status: BALLOTS.sealed };
  const { ballot } = standing;
  return { judge, status: BALLOTS.shown, vote: "choice" in ballot ? { choice: ballot.choice } : { ranking: ballot.ranking }, since: Math.max(standing.at, revealedAt) };
};

const pendingOn: Readonly<Record<Authority, Decider>> = { verdict: DECIDERS.vote, coordinator: DECIDERS.coordinator, owner: DECIDERS.owner };

const resolutionOf = (verdict: StepOf<"verdict"> | undefined, recommended: StepOf<"recommended"> | undefined, outcome: Outcome | null): Resolution => {
  if (verdict !== undefined) return { kind: "final", choice: verdict.choice, since: verdict.at };
  // A vote that is won is a recommendation until the verdict is recorded: a count in progress can still change.
  const voted: Recommendation | null = typeof outcome?.winner !== "number" ? null : { by: DECIDERS.vote, winner: outcome.winner, parts: [] };
  const named = recommended?.choice ?? voted;
  if (outcome !== null) return { kind: "pending", on: pendingOn[outcome.authority], recommended: named };
  return named === null ? { kind: "open" } : { kind: "pending", on: DECIDERS.owner, recommended: named };
};

/**
 * A competition as it stood at one moment of the shift, from its records alone: the same records at
 * the same moment give the same state, whether the shift is live, replayed or sought backwards.
 * A step recorded after the moment is never used.
 */
export const competitionAt = (record: CompetitionRecord, clock: CompetitionClock): CompetitionState => {
  const past = record.steps.map((step, place) => ({ ...step, place })).filter((step) => step.at <= clock.at);
  const { offer, changed } = offerOf(record, past, clock.at);
  const counted = past.findLast(isOf("counted"));
  const lastBallot = past.findLast(isOf("ballot"))?.place ?? -1;

  const presentations = [...offer.keys()].sort((left, right) => left - right).map((number) => ({ number, presented: presentationOf(number, past, clock.gesture) }));
  const presenting = presentations.find(({ presented }) => presented !== null && clock.at < presented.to)?.number ?? null;
  const waiting = presentations.some(({ presented }) => presented === null);
  const revealed = presentations.length > 0 && !waiting && presenting === null;
  const revealedAt = revealed ? Math.max(...presentations.map(({ presented }) => presented?.to ?? 0)) : null;

  // The record counts ballots in the order recorded, so a set-aside one is found by its place among them.
  const refused = new Map(counted?.outcome.setAside.filter((aside) => aside.reason !== "replaced").map((aside) => [aside.ballot, aside.reason === "stale" ? BALLOTS.stale : BALLOTS.invalid]));
  const order = record.steps.flatMap((step, place) => (step.kind === "ballot" ? [place] : []));
  const cast = past.filter(isOf("ballot")).map((step) => ({ ...step, refused: isStale(step.ballot, offer) ? BALLOTS.stale : (refused.get(order.indexOf(step.place)) ?? null) }));
  const ballots = record.judges.map((judge) => ballotOf(judge, cast, revealedAt));

  const current = counted !== undefined && counted.place > Math.max(changed, lastBallot) ? counted.outcome : null;
  const outcome = revealed ? current : null;
  const lastOf = <K extends "verdict" | "recommended">(kind: K) => past.findLast((step): step is Placed<StepOf<K>> => step.kind === kind && step.place > changed);
  const resolution = resolutionOf(lastOf("verdict"), lastOf("recommended"), outcome);

  const open = waiting ? PHASES.gathering : PHASES.judging;
  const unsettled = presenting === null ? open : PHASES.presenting;
  return {
    phase: resolution.kind === "final" ? PHASES.settled : unsettled,
    strategy: record.strategy,
    candidates: presentations.map((candidate) => {
      const round = outcome?.rounds.findIndex(({ eliminated }) => eliminated === candidate.number) ?? -1;
      return { ...candidate, eliminated: round === -1 ? null : round + 1 };
    }),
    presenting,
    revealed,
    ballots,
    outcome,
    resolution,
    since: past.at(-1)?.at ?? null,
  };
};

/** Every candidate a choice takes work from, by number; more than one is a combined result. */
export const sharersOf = ({ winner, parts }: Choice): readonly number[] => (winner === null ? [] : [...new Set([winner, ...parts])].sort((left, right) => left - right));

/** One fact about a competition, for whoever reads rather than watches: `floor.competition.<fact>` words it. */
export interface CompetitionFact {
  readonly fact: FactKey;
  /** The numbers in it; several are given as one list, in order. */
  readonly values: Readonly<Record<string, number | string>>;
}
export type FactKey =
  | "presenting" | "unpresented" | "presented"
  | "ballot.none" | "ballot.sealed" | "ballot.stale" | "ballot.invalid" | "ballot.choice" | "ballot.ranking" | "ballot.recommends"
  | "total" | "eliminated" | "transfer" | "needed"
  | "noMajority" | "tied" | "noValidBallots"
  | `recommended.${Recommendation["by"]}` | "recommendedCombined" | `pending.${Decider}`
  | `final.${Decider}` | "winner" | "combined" | "noWinner" | "voteDiffers";

const listed = (numbers: readonly number[]): string => numbers.join(", ");

const ballotFact = (ballot: BallotState, strategy: Strategy): CompetitionFact => {
  const { judge } = ballot;
  if (ballot.status !== BALLOTS.shown) return { fact: `ballot.${ballot.status}`, values: { judge } };
  if ("ranking" in ballot.vote) return { fact: "ballot.ranking", values: { judge, candidates: listed(ballot.vote.ranking) } };
  return { fact: strategy === STRATEGIES.coordinator ? "ballot.recommends" : "ballot.choice", values: { judge, candidate: ballot.vote.choice } };
};

const countFacts = ({ finding, needed, rounds, tied }: Outcome): readonly CompetitionFact[] => [
  ...(needed === null ? [] : [{ fact: "needed", values: { votes: needed } } as const]),
  ...rounds.flatMap(({ totals, eliminated, transfers }, index): readonly CompetitionFact[] => {
    const round = index + 1;
    return [
      ...totals.map(({ candidate, votes }) => ({ fact: "total", values: { round, candidate, votes } }) as const),
      ...(eliminated === null ? [] : [{ fact: "eliminated", values: { round, candidate: eliminated } } as const]),
      ...transfers.map(({ judge, to }) => ({ fact: "transfer", values: { judge, candidate: to } }) as const),
    ];
  }),
  ...(finding === FINDINGS.noMajority ? [{ fact: "noMajority", values: {} } as const] : []),
  ...(finding === FINDINGS.tiedLast ? [{ fact: "tied", values: { candidates: listed(tied) } } as const] : []),
  ...(finding === FINDINGS.noValidBallots ? [{ fact: "noValidBallots", values: {} } as const] : []),
];

/** How the result stands, apart from the votes: what is recommended, who it waits for, or the final verdict. */
export const resolutionFacts = ({ resolution, outcome }: CompetitionState): readonly CompetitionFact[] => {
  if (resolution.kind === "open") return [];
  if (resolution.kind === "pending") {
    const { on, recommended } = resolution;
    const sharers = recommended === null ? [] : sharersOf(recommended);
    const pending = { fact: `pending.${on}`, values: {} } as const;
    if (recommended === null || sharers.length === 0) return [pending];
    if (sharers.length > 1) return [{ fact: "recommendedCombined", values: { candidates: listed(sharers) } }, pending];
    return [{ fact: `recommended.${recommended.by}`, values: { candidate: listed(sharers) } }, pending];
  }
  const { choice } = resolution;
  const sharers = sharersOf(choice);
  const result: CompetitionFact = sharers.length > 1 ? { fact: "combined", values: { candidates: listed(sharers) } } : { fact: "winner", values: { candidate: listed(sharers) } };
  const voted = outcome?.winner ?? null;
  return [
    { fact: `final.${choice.by}`, values: {} },
    sharers.length === 0 ? { fact: "noWinner", values: {} } : result,
    ...(voted !== null && voted !== choice.winner ? [{ fact: "voteDiffers", values: { candidate: voted } } as const] : []),
  ];
};

/** The competition's state as facts in reading order: the result first, then the candidates, the ballots and the count. */
export const factsOf = (state: CompetitionState): readonly CompetitionFact[] => {
  const numbersOf = (presented: boolean) => state.candidates.filter((candidate) => (candidate.presented !== null) === presented && candidate.number !== state.presenting).map(({ number }) => number);
  const [done, left] = [numbersOf(true), numbersOf(false)];
  return [
    ...resolutionFacts(state),
    ...(state.presenting === null ? [] : [{ fact: "presenting", values: { candidate: state.presenting } } as const]),
    ...(done.length === 0 ? [] : [{ fact: "presented", values: { candidates: listed(done) } } as const]),
    ...(left.length === 0 ? [] : [{ fact: "unpresented", values: { candidates: listed(left) } } as const]),
    ...state.ballots.map((ballot) => ballotFact(ballot, state.strategy)),
    ...(state.outcome === null ? [] : countFacts(state.outcome)),
  ];
};
