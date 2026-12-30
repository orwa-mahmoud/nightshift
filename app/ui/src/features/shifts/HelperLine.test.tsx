import { ITEM_STATES, SHIFT_STATES, type ShiftDetail } from "@contracts/shifts";
import { HELPER_ENDS, type TimelineHelper } from "@contracts/timeline";
import { screen } from "@testing-library/react";
import { MemoryRouter } from "react-router";
import { describe, expect, it } from "vitest";
import { renderWithProviders } from "../../../test/render";
import { emptyShift } from "../../../test/shift";
import { NOBODY } from "./at-work";
import { castOf } from "./floor/cast";
import { useChips } from "./item-facts";
import { nightOf } from "./night";
import { helperGroups } from "./shift-insights";
import { ShiftMoments } from "./ShiftMoments";

const FROM = 1_797_728_400;
const helper = (id: string, over: Partial<TimelineHelper> = {}): TimelineHelper => ({ id, from: FROM, to: FROM + 120, ended: HELPER_ENDS.finished, itemId: null, host: "cursor", model: null, name: null, task: null, subagent: false, tokens: null, ...over });
const SHIFT = emptyShift("night", { state: SHIFT_STATES.armed, items: [{ number: 4, id: "aa11", title: "Wire the lamp", state: ITEM_STATES.open, closing: null, ownerMarked: false, receiptId: null, criteria: [], builder: null }] });
const nightWith = (helpers: readonly TimelineHelper[]) => nightOf({ projectId: "p", shiftId: "night", events: [], decisions: { parked: 0, answered: 0 }, after: {}, seats: [], records: [], helpers });

const Chips = ({ shift, helpers }: Readonly<{ shift: ShiftDetail; helpers: readonly TimelineHelper[] }>) => {
  const chips = useChips(shift, castOf(nightWith(helpers).events, []));
  return shift.items.flatMap((item) => chips(item, NOBODY)).map(({ key, label }) => <p key={key} data-testid="chip">{label}</p>);
};

describe("an agent noticed at work", () => {
  it("stands on a finished item beside the Coordinator that worked it, and not in its place", () => {
    const done = { ...SHIFT, items: SHIFT.items.map((item) => ({ ...item, state: ITEM_STATES.ticked })), models: [{ model: "claude-sonnet-5-6", host: "claude", connection: null, seconds: 60, output: 5 }] };
    renderWithProviders(<Chips shift={done} helpers={[helper("a", { itemId: "aa11" }), helper("b", { itemId: "aa11" }), helper("c")]} />);
    const labels = screen.getAllByTestId("chip").map((chip) => chip.textContent);
    expect(labels).toHaveLength(2);
    expect(labels[0]).toContain("Sonnet 5.6");
    expect(labels[1]).toContain("2");
  });

  it("is one row of the timeline that says what is known of it, and that the rest is not", () => {
    const { events } = nightWith([helper("a", { tokens: 0, itemId: "aa11" }), helper("b"), helper("c", { to: null, ended: null })]);
    renderWithProviders(<MemoryRouter><ShiftMoments projectId="p" shift={SHIFT} events={events} decisions={{ decisions: [], missing: [], moved: new Map(), isPending: false, error: null, hasData: true, refetch: () => undefined }} empty="" onOpenDecision={() => undefined} /></MemoryRouter>);
    const rows = screen.getAllByTestId("helper");
    expect(rows).toHaveLength(3);
    // A count of nothing is a count; one nobody told is none.
    expect(rows.map((row) => (row.lastElementChild?.textContent ?? "").includes("not known"))).toEqual([false, true, false]);
    expect(rows.map((row) => row.dataset.working)).toEqual(["false", "false", "true"]);
    expect(rows[0]).toHaveTextContent("4");
  });

  it("adds up with others of its program and model, and leaves the tokens out when one does not tell", () => {
    const [cursor, codex] = helperGroups([helper("a", { tokens: 10 }), helper("b"), helper("c", { host: "codex", tokens: 5, to: null, ended: null })], (FROM + 60) * 1000);
    expect(cursor).toMatchObject({ helpers: 2, seconds: 240, tokens: null });
    expect(codex).toMatchObject({ helpers: 1, seconds: 60, tokens: 5 });
  });
});
