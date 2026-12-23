import type { ItemCompetition, Judging } from "@contracts/shifts";
import { type CompetitionFact, competitionAt, type CompetitionRecord, type CompetitionStep, factsOf, resolutionFacts } from "./floor/scene/competition-state";
import type { CompetitionHappening } from "@contracts/timeline";

/**
 * The vote a competition's own record holds, as the steps the floor follows: every candidate put
 * before the Judges, their ballots in the order recorded, the count once it was made, and the result.
 */
const recordOf = ({ strategy, judges, candidates, ballots, asked, outcome, settled }: Judging): CompetitionRecord => {
  const voted = new Set(ballots.map(({ judge }) => judge));
  const isCounted = settled !== null || (asked.length > 0 && asked.every((judge) => voted.has(judge)));
  const happened: readonly CompetitionHappening[] = [
    ...candidates.map(({ number, revisions }) => ({ kind: "presented", candidate: number, revisions }) as const),
    ...ballots.map((ballot) => ({ kind: "ballot", ballot }) as const),
    ...(isCounted ? [{ kind: "counted", outcome } as const] : []),
    ...(settled === null ? [] : [{ kind: "verdict", choice: { by: settled.by, winner: settled.candidate, parts: settled.with } } as const]),
  ];
  return {
    strategy,
    candidates: candidates.map(({ number }) => ({ number, since: 0 })),
    judges: judges.map(({ number }) => number),
    steps: happened.map((step, at): CompetitionStep => ({ ...step, at })),
  };
};

/** What a competition's ballots have come to: the result as it stands, then every ballot, round and transfer; null while no Judge was asked, or none is named. */
export const votesOf = ({ judging }: Pick<ItemCompetition, "judging">): { readonly result: readonly CompetitionFact[]; readonly count: readonly CompetitionFact[] } | null => {
  if (judging === null || judging.judges.length === 0) return null;
  const state = competitionAt(recordOf(judging), { at: Number.MAX_SAFE_INTEGER, gesture: 0 });
  const result = resolutionFacts(state);
  return { result, count: factsOf(state).slice(result.length) };
};
