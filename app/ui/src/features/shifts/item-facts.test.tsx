import { AGENT_ROLES, ITEM_STATES, SHIFT_STATES, type ShiftDetail, type ShiftItem, type ShiftModel } from "@contracts/shifts";
import { screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { renderWithProviders } from "../../../test/render";
import { emptyShift } from "../../../test/shift";
import { type AtWork, NOBODY } from "./at-work";
import { castOf, type CastSeat } from "./floor/cast";
import { COORDINATOR, WORKER_STATES } from "./floor/replay";
import { useItemFacts } from "./item-facts";
import { paceOf } from "./shift-insights";

const FROM = 1_797_728_400;
const FABLE = "claude-fable-5-2";
const OPUS = "claude-opus-5-6";
const ran = (model: string): ShiftModel => ({ host: "claude", connection: null, model });
const seat = (itemId: string, model: string, over: Partial<CastSeat> = {}): CastSeat => ({ from: FROM, to: FROM + 600, itemId, role: null, number: null, subagent: false, ...ran(model), ...over });
const item = (number: number, id: string, state: ShiftItem["state"] = ITEM_STATES.ticked): ShiftItem => ({ number, id, title: id, state, closing: null, ownerMarked: false, receiptId: null, criteria: [], builder: null });
const ITEMS = [item(1, "aa11"), item(2, "bb22"), item(3, "cc33")];
const BUILDER = emptyShift("night-builder-cc33", { role: AGENT_ROLES.builder, number: null, itemId: "cc33", parentId: "night", models: [ran(OPUS)] });
/** The Coordinator ran on both models, and its Builder on one of them. */
const SHIFT = emptyShift("night", { state: SHIFT_STATES.ended, items: ITEMS, models: [ran(FABLE), ran(OPUS)], agents: [BUILDER] });

const Who = ({ shift, seats, work = NOBODY }: Readonly<{ shift: ShiftDetail; seats: readonly CastSeat[]; work?: AtWork }>) => {
  const factsOf = useItemFacts({ shift, work, pace: paceOf([], null, 0), cast: castOf([], seats) });
  return shift.items.map((one) => <p key={one.id} data-testid="who">{factsOf(one).who}</p>);
};
const who = (shift: ShiftDetail, seats: readonly CastSeat[], work?: AtWork): readonly string[] => {
  renderWithProviders(<Who shift={shift} seats={seats} {...(work === undefined ? {} : { work })} />);
  return screen.getAllByTestId("who").map((line) => line.textContent);
};

describe("who an item names", () => {
  it("is the model its own sessions name, and each of them when there were several", () => {
    const told = who(SHIFT, [seat("aa11", OPUS), seat("bb22", FABLE), seat("bb22", OPUS, { from: FROM + 900, to: null })]);
    expect(told[0]).toContain("Opus 5.6");
    expect(told[0]).not.toContain("Fable");
    expect(told[1]).toMatch(/Fable 5\.2.*Opus 5\.6/u);
    expect(told[2]).toContain("Opus 5.6");
  });

  it("is no model when its sessions name none, whatever the shift ran on", () => {
    const told = who(SHIFT, [seat("aa11", ""), seat("cc33", OPUS)]);
    expect(told[0]).toContain("Model not recorded");
    expect(told[1]).toBe("");
  });

  it("names the Coordinator beside a Builder only when it worked the item with another model", () => {
    expect(who(SHIFT, [seat("cc33", OPUS)])[2]).not.toContain("Coordinator");
  });

  it("names the other model of the Coordinator beside a Builder's", () => {
    expect(who(SHIFT, [seat("cc33", FABLE)])[2]).toMatch(/Opus 5\.6.*Coordinator · Fable 5\.2/u);
  });

  it("is who works on it now, with the model it was worked with before", () => {
    const live = { ...SHIFT, state: SHIFT_STATES.armed, items: [item(1, "aa11", ITEM_STATES.open)] };
    const work: AtWork = { ...NOBODY, agents: [{ id: COORDINATOR, role: COORDINATOR, number: null, itemId: "aa11", state: WORKER_STATES.working }] };
    const told = who(live, [seat("aa11", FABLE), seat("aa11", OPUS, { from: FROM + 900, to: null })], work);
    expect(told[0]).toMatch(/Opus 5\.6.*Fable 5\.2/u);
  });
});
