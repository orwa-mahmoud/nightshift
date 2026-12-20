import type { Ballot, Choice, Outcome, Strategy, Vote } from "@contracts/timeline";
import type { CompetitionRecord, CompetitionStep } from "./competition-state";

/** One gesture lasts a second, and a minute of the shift passes between steps. */
export const GESTURE = 1000;
export const MINUTE = 60 * GESTURE;

/** What happened, without its time: each step is a minute after the one before. */
type Happened<S = CompetitionStep> = S extends CompetitionStep ? Omit<S, "at"> : never;

const first = (candidate: number) => ({ repo: `c${String(candidate)}-1` });
const second = (candidate: number) => ({ repo: `c${String(candidate)}-2` });

export const presented = (candidate: number, again = false): Happened => ({ kind: "presented", candidate, revisions: again ? second(candidate) : first(candidate) });
export const revised = (candidate: number): Happened => ({ kind: "revised", candidate, revisions: second(candidate) });
/** A ballot cast after examining candidates 1 to `of`, those in `again` at their second revision. */
export const voted = (judge: number, vote: Vote, of: number, again: readonly number[] = []): Happened => {
  const examined: Ballot["examined"] = Array.from({ length: of }, (_, index) => index + 1).map((number) => ({ number, revisions: again.includes(number) ? second(number) : first(number) }));
  return { kind: "ballot", ballot: { judge, examined, ...vote } };
};
export const counted = (outcome: Partial<Outcome>): Happened => ({
  kind: "counted",
  outcome: { finding: "not-put-to-vote", winner: null, tied: [], authority: "coordinator", needed: null, rounds: [], missing: [], setAside: [], ...outcome },
});
/** The Coordinator goes on without a candidate nobody could build, or without a Judge's vote. */
export const withdrawn = (candidate: number): Happened => ({ kind: "withdrawn", candidate });
export const withoutJudge = (judge: number): Happened => ({ kind: "withoutJudge", judge });
export const verdict = (choice: Choice): Happened => ({ kind: "verdict", choice });

export const competition = (strategy: Strategy, candidates: number, judges: number, happened: readonly Happened[]): CompetitionRecord => ({
  strategy,
  candidates: Array.from({ length: candidates }, (_, index) => ({ number: index + 1, since: 0 })),
  judges: Array.from({ length: judges }, (_, index) => index + 1),
  steps: happened.map((step, index) => ({ ...step, at: (index + 1) * MINUTE })),
});

/** Just after the step of this place, from 1, has played out. */
export const after = (step: number) => ({ at: step * MINUTE + 30 * GESTURE, gesture: GESTURE });

/** Three Judges vote 2–1 for candidate 2 of two. */
export const PANEL = competition("majority", 2, 3, [
  presented(1), presented(2),
  voted(1, { choice: 2 }, 2), voted(2, { choice: 1 }, 2), voted(3, { choice: 2 }, 2),
  counted({ finding: "won", winner: 2, authority: "verdict", needed: 2, rounds: [{ totals: [{ candidate: 1, votes: 1 }, { candidate: 2, votes: 2 }], eliminated: null, transfers: [] }] }),
  verdict({ by: "vote", winner: 2, parts: [] }),
]);

/** Five Judges rank three candidates: candidate 3 leaves first, and its ballot makes candidate 2 the winner. */
export const RUNOFF = competition("ranked", 3, 5, [
  presented(1), presented(2), presented(3),
  voted(1, { ranking: [1, 2, 3] }, 3), voted(2, { ranking: [1, 3, 2] }, 3), voted(3, { ranking: [2, 1, 3] }, 3), voted(4, { ranking: [2, 3, 1] }, 3), voted(5, { ranking: [3, 2, 1] }, 3),
  counted({
    finding: "won", winner: 2, authority: "verdict", needed: 3,
    rounds: [
      { totals: [{ candidate: 1, votes: 2 }, { candidate: 2, votes: 2 }, { candidate: 3, votes: 1 }], eliminated: 3, transfers: [{ judge: 5, to: 2 }] },
      { totals: [{ candidate: 1, votes: 2 }, { candidate: 2, votes: 3 }], eliminated: null, transfers: [] },
    ],
  }),
]);
