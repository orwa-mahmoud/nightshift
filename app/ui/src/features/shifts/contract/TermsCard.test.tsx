import { HTTP_STATUS } from "@contracts/api";
import { CHANGED_BY_HAND, SHIFT_STATES, type ShiftContract, type ShiftDetail } from "@contracts/shifts";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter } from "react-router";
import { afterEach, describe, expect, it, vi } from "vitest";
import { stubFetch } from "../../../../test/fetch-stub";
import { renderWithProviders } from "../../../../test/render";
import { emptyShift } from "../../../../test/shift";
import { ContractActions } from "./ContractActions";
import { TermsCard } from "./TermsCard";
import { TERMS } from "./TermsDialog";

const CONTRACT: ShiftContract = {
  path: ".nightshift/shifts/night/contract.md",
  opening: { heading: "", text: "", revision: "o1" },
  sections: [{ heading: "What done means", text: "- It runs.", revision: "s1" }],
  gates: { heading: "Gates", text: "- `npm test`", revision: "g1" },
  history: {
    contract: [{ by: "Sam", at: "2026-12-30T10:00:00Z", before: "## What done means\n\n- It builds.\n", after: "## What done means\n\n- It runs.\n" }],
    gates: [{ by: CHANGED_BY_HAND, at: "2026-12-30T11:00:00Z", before: "", after: "- `npm test`\n" }],
  },
};
const night = (over: Partial<ShiftDetail> = {}): ShiftDetail =>
  emptyShift("night", { state: SHIFT_STATES.armed, itemFields: ["verify"], contractChanges: { contract: { count: 1, last: { by: "Sam", at: "2026-12-30T10:00:00Z" } }, gates: { count: 1, last: { by: CHANGED_BY_HAND, at: "2026-12-30T11:00:00Z" } } }, ...over });

afterEach(() => vi.unstubAllGlobals());

const show = (shift: ShiftDetail) => {
  const sent: { url: string; body: unknown }[] = [];
  stubFetch(({ url, method, body }) => {
    if (method === "POST") {
      sent.push({ url, body });
      return Response.json(shift);
    }
    return url.endsWith("/contract") ? Response.json(CONTRACT) : new Response(null, { status: HTTP_STATUS.notFound });
  });
  renderWithProviders(<MemoryRouter><ContractActions />{Object.values(TERMS).map((terms) => <TermsCard key={terms} terms={terms} projectId="p1" shift={shift} />)}</MemoryRouter>);
  return sent;
};
const openTerms = async (terms: "contract" | "gates", way: "Read" | "Change" = "Read") => {
  const card = screen.getAllByTestId("terms-card").find((each) => each.dataset.terms === terms);
  if (card === undefined) throw new Error(`no card for the ${terms}`);
  await userEvent.click(within(card).getByRole("button", { name: new RegExp(`^${way}:`) }));
  return within(await screen.findByTestId("terms"));
};

describe("the contract and the gates of a shift", () => {
  it("writes a section on the shift, from the text it was read as", async () => {
    const sent = show(night());
    const dialog = await openTerms("contract", "Change");
    await userEvent.click(dialog.getByRole("button", { name: "Change: What done means" }));
    const text = dialog.getByRole("textbox", { name: "Text" });
    await userEvent.clear(text);
    await userEvent.type(text, "It ships.");
    await userEvent.click(dialog.getByRole("button", { name: "Save" }));
    await waitFor(() => { expect(sent).toEqual([{ url: "/api/projects/p1/shifts/night/items", body: { op: "section", heading: "What done means", text: "It ships.", revision: "s1" } }]); });
  });

  it("opens the gates ready to be written, and writes them on the shift", async () => {
    const sent = show(night());
    const dialog = await openTerms("gates", "Change");
    const text = dialog.getByRole("textbox");
    await userEvent.type(text, " and lint");
    await userEvent.click(dialog.getByRole("button", { name: "Save" }));
    await waitFor(() => { expect(sent).toEqual([{ url: "/api/projects/p1/shifts/night/items", body: { op: "gates", text: "- `npm test` and lint", revision: "g1" } }]); });
  });

  it("only reads what the eye opens, also while the shift runs", async () => {
    show(night());
    const dialog = await openTerms("contract");
    expect(dialog.getByTestId("plan-section")).toHaveTextContent("It runs.");
    expect(dialog.queryByRole("button", { name: /Change|Delete|Add a section|Move/ })).toBeNull();
  });

  it("keeps the history of each its own, with the old text beside the new", async () => {
    show(night());
    const changes = (await openTerms("contract")).getAllByTestId("contract-change");
    expect(changes).toHaveLength(1);
    expect(changes[0]).toHaveTextContent(/by Sam.*It builds\..*It runs\./);
    expect(changes[0]).not.toHaveTextContent("npm test");
  });

  it("offers no change once the shift is over, and still shows what changed", async () => {
    show(night({ state: SHIFT_STATES.ended }));
    const dialog = await openTerms("contract");
    expect(screen.queryByRole("button", { name: /^Change:/ })).toBeNull();
    expect(dialog.getByTestId("plan-section")).toHaveTextContent("It runs.");
    expect(dialog.getAllByTestId("contract-change")).toHaveLength(1);
  });
});
