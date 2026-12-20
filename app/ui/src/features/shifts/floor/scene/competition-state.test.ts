import { i18n } from "@core/i18n";
import { beforeAll, describe, expect, it } from "vitest";
import { after, competition, counted, GESTURE, MINUTE, PANEL, presented, revised, RUNOFF, verdict, voted, withdrawn, withoutJudge } from "./competition.fixture";
import { type CompetitionRecord, competitionAt, type CompetitionFact, factsOf } from "./competition-state";

const at = (record: CompetitionRecord, step: number) => competitionAt(record, after(step));
const factNames = (record: CompetitionRecord, step: number) => factsOf(at(record, step)).map(({ fact }) => fact);
const statuses = (record: CompetitionRecord, step: number) => at(record, step).ballots.map(({ status }) => status);

describe("a competition at a moment", () => {
  it("presents one candidate at a time, each until its presentation ends or the next thing is recorded", () => {
    const presenting = (time: number) => competitionAt(PANEL, { at: time, gesture: GESTURE }).presenting;
    expect([0, MINUTE, 2 * MINUTE - 1, 2 * MINUTE, 3 * MINUTE].map(presenting)).toEqual([null, 1, null, 2, null]);
    const hurried = { ...PANEL, steps: PANEL.steps.map((step, index) => ({ ...step, at: (index + 1) * GESTURE })) };
    expect([GESTURE, 2 * GESTURE, 3 * GESTURE].map((time) => competitionAt(hurried, { at: time, gesture: GESTURE }).presenting)).toEqual([1, 2, null]);
  });

  it("says a Judge has voted, and not for whom, until every candidate was presented", () => {
    const early = competition("majority", 2, 1, [presented(1), voted(1, { choice: 1 }, 2), presented(2)]);
    expect(at(early, 2).ballots).toEqual([{ judge: 1, status: "sealed" }]);
    expect(competitionAt(early, { at: 3 * MINUTE, gesture: GESTURE }).ballots).toEqual([{ judge: 1, status: "sealed" }]);
    expect(at(early, 3).ballots).toMatchObject([{ judge: 1, status: "shown", vote: { choice: 1 } }]);
  });

  it("shows each vote of a panel as it is recorded, and a winner only once the verdict is", () => {
    expect(statuses(PANEL, 4)).toEqual(["shown", "shown", "none"]);
    expect(at(PANEL, 6).resolution).toEqual({ kind: "pending", on: "vote", recommended: { by: "vote", winner: 2, parts: [] } });
    expect(at(PANEL, 7)).toMatchObject({ phase: "settled", resolution: { kind: "final", choice: { by: "vote", winner: 2 } } });
  });

  it("carries a runoff's eliminations and transfers from the count", () => {
    const state = at(RUNOFF, 9);
    expect(state.candidates.map(({ eliminated }) => eliminated)).toEqual([null, null, 1]);
    expect(factsOf(state)).toContainEqual({ fact: "transfer", values: { judge: 5, candidate: 2 } });
    expect(factsOf(state)).toContainEqual({ fact: "ballot.ranking", values: { judge: 2, candidates: "1, 3, 2" } });
  });

  it("opens the votes without a candidate nobody could build, and takes it in once it is built after all", () => {
    const built = competition("majority", 3, 1, [withdrawn(3), presented(1), presented(2), voted(1, { choice: 1 }, 2), presented(3), voted(1, { choice: 3 }, 3)]);
    expect(at(built, 4)).toMatchObject({ revealed: true, withdrawn: [3], ballots: [{ status: "shown", vote: { choice: 1 } }] });
    expect(factNames(built, 4)).not.toContain("unpresented");
    expect(at(built, 5)).toMatchObject({ withdrawn: [], ballots: [{ status: "stale" }] });
    expect(at(built, 6).ballots).toMatchObject([{ status: "shown", vote: { choice: 3 } }]);
  });

  it("says that the Coordinator goes on without a Judge, until the candidates change or it votes after all", () => {
    const steps = [presented(1), presented(2), voted(1, { choice: 1 }, 2), withoutJudge(2)];
    expect(statuses(competition("majority", 2, 2, [...steps, voted(2, { choice: 1 }, 2)]), 4)).toEqual(["shown", "leftOut"]);
    expect(statuses(competition("majority", 2, 2, [...steps, voted(2, { choice: 1 }, 2)]), 5)).toEqual(["shown", "shown"]);
    expect(statuses(competition("majority", 2, 2, [...steps, revised(2)]), 5)).toEqual(["stale", "none"]);
  });

  it("takes votes, count and verdict off the board when a candidate is revised, until it is presented and voted on again", () => {
    const again = competition("majority", 2, 2, [
      presented(1), presented(2), voted(1, { choice: 1 }, 2), voted(2, { choice: 1 }, 2),
      counted({ finding: "won", winner: 1, authority: "verdict", needed: 2, rounds: [{ totals: [{ candidate: 1, votes: 2 }, { candidate: 2, votes: 0 }], eliminated: null, transfers: [] }] }),
      verdict({ by: "vote", winner: 1, parts: [] }),
      revised(2), presented(2, true), voted(1, { choice: 2 }, 2, [2]),
    ]);
    expect(statuses(again, 6)).toEqual(["shown", "shown"]);
    expect(at(again, 7)).toMatchObject({ phase: "gathering", outcome: null, resolution: { kind: "open" }, ballots: [{ status: "stale" }, { status: "stale" }] });
    expect(at(again, 9).ballots).toMatchObject([{ status: "shown", vote: { choice: 2 } }, { status: "stale" }]);
    // Sought back, the moment before the revision is as it was.
    expect(at(again, 6)).toMatchObject({ phase: "settled", outcome: { winner: 1 } });
  });

  it("drops votes cast before a candidate joined or was withdrawn", () => {
    const steps = [presented(1), presented(2), voted(1, { choice: 1 }, 2)];
    const left = competition("majority", 2, 1, [...steps, { kind: "withdrawn", candidate: 2 }]);
    expect(statuses(left, 4)).toEqual(["stale"]);
    expect(at(left, 4).candidates.map(({ number }) => number)).toEqual([1]);
    const base = competition("majority", 2, 1, steps);
    const joined = { ...base, candidates: [...base.candidates, { number: 3, since: 4 * MINUTE }] };
    expect([statuses(joined, 3), statuses(joined, 4)]).toEqual([["shown"], ["stale"]]);
  });

  it("keeps a Judge's valid ballot when a later one does not count", () => {
    const record = competition("majority", 2, 1, [presented(1), presented(2), voted(1, { choice: 2 }, 2), voted(1, { choice: 9 }, 2), counted({ setAside: [{ ballot: 1, judge: 1, reason: "not-a-candidate", candidates: [9] }] })]);
    expect(at(record, 5).ballots).toMatchObject([{ status: "shown", vote: { choice: 2 } }]);
  });

  it("leaves a tie, a missing vote and a recommendation with whoever decides", () => {
    const tie = competition("ranked", 2, 3, [presented(1), presented(2), voted(1, { ranking: [1, 2] }, 2), voted(2, { ranking: [2, 1] }, 2), counted({ finding: "tied-last", tied: [1, 2], needed: 2, missing: [3] })]);
    expect(factNames(tie, 5)).toEqual(expect.arrayContaining(["pending.coordinator", "tied", "ballot.none"]));
    const advice = competition("coordinator", 2, 1, [presented(1), presented(2), voted(1, { choice: 2 }, 2), counted({}), verdict({ by: "coordinator", winner: 1, parts: [] })]);
    expect(factNames(advice, 4)).toEqual(expect.arrayContaining(["pending.coordinator", "ballot.recommends"]));
    expect(at(advice, 5).resolution).toMatchObject({ kind: "final", choice: { by: "coordinator", winner: 1 } });
  });

  it("waits for the owner, and keeps the vote beside a different choice", () => {
    const reserved = competition("majority", 2, 1, [presented(1), presented(2), voted(1, { choice: 2 }, 2), counted({ finding: "won", winner: 2, authority: "owner", needed: 1 }), verdict({ by: "owner", winner: 1, parts: [] })]);
    expect(at(reserved, 4).resolution).toMatchObject({ kind: "pending", on: "owner", recommended: { by: "vote", winner: 2 } });
    expect(factsOf(at(reserved, 5))).toEqual(expect.arrayContaining([{ fact: "winner", values: { candidate: "1" } }, { fact: "voteDiffers", values: { candidate: 2 } }]));
  });

  it("uses nothing recorded after the moment, so a live shift and its replay agree", () => {
    for (const record of [PANEL, RUNOFF]) {
      for (let step = 0; step <= record.steps.length; step += 1) {
        const soFar = { ...record, steps: record.steps.slice(0, step) };
        expect(at(record, step)).toEqual(at(soFar, step));
      }
    }
  });
});

describe("the competition in words", () => {
  beforeAll(() => i18n.loadNamespaces("shifts"));
  const worded = ({ fact, values }: CompetitionFact) => i18n.t(`floor.competition.${fact}`, { ns: "shifts", ...values });

  it("has words for every fact it gives, with nothing left to fill in", () => {
    const both = competition("coordinator", 3, 2, [presented(1), presented(2), presented(3), counted({ finding: "no-valid-ballots", authority: "owner" }), { kind: "recommended", choice: { by: "coordinator", winner: 1, parts: [2] } }, verdict({ by: "owner", winner: null, parts: [] })]);
    for (const record of [PANEL, RUNOFF, both]) {
      for (let step = 0; step <= record.steps.length; step += 1) {
        for (const fact of factsOf(at(record, step))) expect(worded(fact)).not.toMatch(/floor\.competition|\{\{/);
      }
    }
  });
});
