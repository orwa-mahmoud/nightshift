import type { ItemCompetition, ShiftDetail } from "@contracts/shifts";
import { COMPETITION_PACES, ITEM_STATES, CANDIDATE_STATES, SHIFT_PLACES, VERDICT_STANDINGS } from "@contracts/shifts";
import { cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { stubFetch } from "../../../test/fetch-stub";
import { renderWithProviders } from "../../../test/render";
import { emptyShift } from "../../../test/shift";
import { Competitions } from "./Competitions";

const candidate = (number: number, over: Partial<ItemCompetition["candidates"][number]> = {}): ItemCompetition["candidates"][number] => ({
  number,
  seat: "codex",
  state: CANDIDATE_STATES.ended,
  agent: `night-builder${String(number)}-aa11`,
  branch: `shift/night-builder${String(number)}-aa11`,
  commits: "2",
  account: null,
  ...over,
});

const COMPETITION: ItemCompetition = {
  itemId: "aa11",
  count: 3,
  pace: COMPETITION_PACES.sequential,
  paceWords: "one after the other",
  judge: { person: true, coordinator: false, models: ["claude model opus"] },
  strategy: "majority",
  judging: null,
  candidates: [candidate(1, { seat: "claude model opus", account: ".nightshift/shifts/night/receipts/01-x-aa11/candidates/candidate-1.md" }), candidate(2), candidate(3, { seat: "", state: CANDIDATE_STATES.waiting, agent: null, branch: "", commits: "" })],
  judges: [{ number: 1, seat: "claude model opus", state: CANDIDATE_STATES.ended, agent: "night-judge1-aa11", branch: "", commits: "", account: null }],
  verdicts: [{ take: 1, with: [], by: "judge 1", standing: VERDICT_STANDINGS.recommended, at: "2026-12-13 10:00", why: "It passes the bench." }],
};

const shiftWith = (competitions: readonly ItemCompetition[], over: Partial<ShiftDetail> = {}): ShiftDetail =>
  emptyShift("night", {
    place: SHIFT_PLACES.live,
    items: [{ number: 1, id: "aa11", title: "Speed up the export.", state: ITEM_STATES.open, closing: null, ownerMarked: false, receiptId: null, criteria: [], builder: null }],
    competitions,
    ...over,
  });

describe("an item's competition on its shift's page", () => {
  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
  });

  it("shows nothing for a shift whose items are each worked once", () => {
    renderWithProviders(<Competitions projectId="p1" shift={shiftWith([])} />);
    expect(screen.queryByTestId("competitions")).toBeNull();
  });

  it("shows each candidate, the Judges and the recommendation, and says the item waits for the person", async () => {
    renderWithProviders(<Competitions projectId="p1" shift={shiftWith([COMPETITION])} />);
    const item = within(await screen.findByTestId("item-competition"));
    expect(item.getByText("1. Speed up the export.")).toBeInTheDocument();
    expect(item.getByText("3 candidates, one after the other. Majority vote, judged by you, after claude · opus.")).toBeInTheDocument();
    expect(item.getAllByTestId("competition-candidate").map((row) => [row.getAttribute("data-candidate"), row.getAttribute("data-state")])).toEqual([["1", "ended"], ["2", "ended"], ["3", "waiting"]]);
    expect(item.getByText("the item's own Builder")).toBeInTheDocument();
    expect(item.getByRole("link", { name: "Read its account" })).toHaveAttribute("href", expect.stringContaining("candidates/candidate-1.md"));
    expect(item.getByTestId("competition-judge")).toHaveTextContent("Judge 1 · claude · opus · Ended");
    expect(item.getByTestId("competition-verdict")).toHaveTextContent(/^Candidate 1 is recommendedBy Judge 1 · .+It passes the bench\.$/);
    expect(item.getByTestId("competition-waits")).toHaveTextContent("This item waits for your choice.");
  });

  it("asks for no choice while nothing has been built or recommended", async () => {
    const waiting: ItemCompetition = { ...COMPETITION, verdicts: [], candidates: COMPETITION.candidates.map((candidate) => ({ ...candidate, state: CANDIDATE_STATES.waiting })) };
    renderWithProviders(<Competitions projectId="p1" shift={shiftWith([waiting])} />);
    expect(await screen.findByTestId("item-competition")).toBeInTheDocument();
    expect(screen.queryByTestId("competition-waits")).toBeNull();
  });

  it("records the person's choice of one candidate with parts of another", async () => {
    const sent: unknown[] = [];
    stubFetch(({ url, method, body }) => {
      if (method === "POST" && url === "/api/projects/p1/shifts/night/items/aa11/competition") {
        sent.push(body);
        return Response.json({ competition: null });
      }
      return new Response(null, { status: 404 });
    });
    renderWithProviders(<Competitions projectId="p1" shift={shiftWith([COMPETITION])} />);
    fireEvent.click(await screen.findByRole("button", { name: "Choose a candidate" }));
    const form = within(screen.getByTestId("competition-choice"));
    const confirm = form.getByRole("button", { name: "Record my choice" });
    expect(confirm).toBeDisabled();
    fireEvent.click(form.getByRole("combobox", { name: "Take" }));
    // Only the candidates that were made can be taken.
    expect((await screen.findAllByRole("option")).map((option) => option.textContent)).toEqual(["Candidate 1 · claude · opus", "Candidate 2 · codex"]);
    fireEvent.click(screen.getByRole("option", { name: "Candidate 2 · codex" }));
    // The label names both the field and its list of choices; the field is the one to open.
    const combine = form.getAllByLabelText("Combine parts of").find((element) => element.tagName === "INPUT");
    if (combine === undefined) throw new Error("the field to combine candidates is not on the form");
    fireEvent.click(combine);
    fireEvent.click(await screen.findByRole("option", { name: "Candidate 1 · claude · opus" }));
    fireEvent.change(form.getByRole("textbox", { name: "Why" }), { target: { value: "Two is simpler; keep the tests from one." } });
    fireEvent.click(confirm);
    await waitFor(() => { expect(sent).toEqual([{ take: 2, with: [1], why: "Two is simpler; keep the tests from one." }]); });
    expect(await screen.findByText("Your choice is recorded. The shift is told and merges it.")).toBeInTheDocument();
  });

  it("offers no candidate that is still being built", async () => {
    const building: ItemCompetition = { ...COMPETITION, verdicts: [], candidates: [candidate(1, { state: CANDIDATE_STATES.running }), candidate(2, { state: CANDIDATE_STATES.running })] };
    renderWithProviders(<Competitions projectId="p1" shift={shiftWith([building])} />);
    expect(await screen.findByTestId("item-competition")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Choose a candidate" })).toBeNull();
  });

  it("shows the choice that stands first, marks its candidate, and offers no choice on a filed shift", async () => {
    const chosen: ItemCompetition = { ...COMPETITION, verdicts: [...COMPETITION.verdicts, { take: 2, with: [1], by: "the person", standing: VERDICT_STANDINGS.chosen, at: "2026-12-13 10:20", why: "Simpler." }] };
    renderWithProviders(<Competitions projectId="p1" shift={shiftWith([chosen], { place: SHIFT_PLACES.filed, archive: "2026-12-13-night" })} />);
    const verdicts = await screen.findAllByTestId("competition-verdict");
    expect(verdicts.map((verdict) => verdict.getAttribute("data-standing"))).toEqual([VERDICT_STANDINGS.chosen, VERDICT_STANDINGS.recommended]);
    expect(verdicts[0]).toHaveTextContent("Candidate 2 was chosen, with parts of 1");
    expect(screen.getAllByTestId("competition-candidate").find((row) => row.getAttribute("data-taken") === "true")).toHaveAttribute("data-candidate", "2");
    expect(screen.queryByTestId("competition-waits")).toBeNull();
    expect(screen.queryByRole("button", { name: "Choose a candidate" })).toBeNull();
  });

  const voted = (over: Partial<NonNullable<ItemCompetition["judging"]>> = {}): NonNullable<ItemCompetition["judging"]> => {
    const examined = [1, 2, 3].map((number) => ({ number, revisions: { shop: `r${String(number)}` } }));
    return {
      strategy: "ranked",
      judges: [1, 2, 3].map((number) => ({ number, seat: "codex" })),
      ownerDecides: false,
      candidates: examined,
      ballots: [{ judge: 1, ranking: [2, 1, 3], examined }, { judge: 2, ranking: [1, 2, 3], examined }, { judge: 3, ranking: [3, 2, 1], examined }],
      asked: [1, 2, 3],
      outcome: { finding: "won", winner: 2, tied: [], authority: "verdict", needed: 2, rounds: [{ totals: [{ candidate: 1, votes: 1 }, { candidate: 2, votes: 1 }, { candidate: 3, votes: 1 }], eliminated: 3, transfers: [{ judge: 3, to: 2 }] }, { totals: [{ candidate: 1, votes: 1 }, { candidate: 2, votes: 2 }], eliminated: null, transfers: [] }], missing: [], setAside: [] },
      settled: { by: "vote", candidate: 2, with: [] },
      ...over,
    };
  };

  it("tells a settled vote from its record alone: every ballot, the round that moved one, and the winner, also once the shift is filed", async () => {
    const filed = shiftWith([{ ...COMPETITION, strategy: "ranked", judges: [], judging: voted() }], { place: SHIFT_PLACES.filed, archive: "night" });
    renderWithProviders(<Competitions projectId="p1" shift={filed} />);
    const votes = await screen.findByTestId("competition-votes");
    expect(votes).toHaveTextContent("Candidate 2 wins.");
    expect(votes).toHaveTextContent("Judge 1 ranks the candidates in this order: 2, 1, 3.");
    expect(votes).toHaveTextContent("The vote of Judge 3 moves to candidate 2.");
    // The agents are gone; the record still names who judged.
    expect(screen.getAllByTestId("competition-judge")).toHaveLength(3);
  });

  it("tells what the Judges recommend where the Coordinator decides, and never of a counted vote", async () => {
    const examined = [1, 2].map((number) => ({ number, revisions: { shop: `r${String(number)}` } }));
    const advice = voted({
      strategy: "coordinator",
      candidates: examined,
      ballots: [1, 3].map((judge) => ({ judge, choice: 2, examined })),
      outcome: { finding: "not-put-to-vote", winner: null, tied: [], authority: "coordinator", needed: null, rounds: [{ totals: [{ candidate: 1, votes: 0 }, { candidate: 2, votes: 2 }], eliminated: null, transfers: [] }], missing: [2], setAside: [] },
      settled: { by: "coordinator", candidate: 1, with: [] },
    });
    renderWithProviders(<Competitions projectId="p1" shift={shiftWith([{ ...COMPETITION, strategy: "coordinator", judging: advice }])} />);
    const told = await screen.findByTestId("competition-votes");
    expect(told).toHaveTextContent("Judge 1 recommends candidate 2.");
    expect(told).toHaveTextContent("Judge 2 has not recommended a candidate.");
    expect(told).toHaveTextContent("Candidate 1 wins.");
    expect(told).not.toHaveTextContent(/vote|round/i);
  });

  it("names no winner while a Judge has not voted", async () => {
    const some = voted();
    renderWithProviders(<Competitions projectId="p1" shift={shiftWith([{ ...COMPETITION, strategy: "ranked", judging: { ...some, ballots: some.ballots.slice(0, 2), settled: null } }])} />);
    const votes = await screen.findByTestId("competition-votes");
    expect(votes).toHaveTextContent("Judge 3 has not voted.");
    expect(votes).not.toHaveTextContent(/wins|favours/);
  });
});
