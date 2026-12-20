import { type Decision, DECISION_STATES } from "@contracts/plans";
import { fireEvent, screen, within } from "@testing-library/react";
import { useState } from "react";
import { MemoryRouter } from "react-router";
import { describe, expect, it } from "vitest";
import { renderWithProviders } from "../../../test/render";
import type { ProjectDecision } from "./answer";
import { decisionKey } from "./answer";
import { DecisionReader, DecisionView } from "./DecisionView";

const DECISION: ProjectDecision = {
  id: "k7qm",
  title: "Keep the column name",
  kind: "decision",
  status: "open",
  state: DECISION_STATES.open,
  shift: "export-notes",
  item: "n2co",
  by: "",
  created: "2026-11-18 07:05 (UTC+04:00)",
  answered: "",
  answeredAt: "",
  answer: "",
  archived: false,
  notice: false,
  text: "Renaming it would break the one reader.",
  path: "inbox/decisions/keep-the-column-name-k7qm.md",
  receipt: null,
  ask: null,
  followUp: false, priority: null, tags: [],
  projectId: "p1",
  projectName: "harbor",
} satisfies Decision & Record<string, unknown>;

/** The open decision, and a list a live update can empty, as the decisions list holds them. */
const Holder = () => {
  const [decisions, setDecisions] = useState<readonly ProjectDecision[]>([DECISION]);
  const [openKey, setOpenKey] = useState<string | null>(decisionKey(DECISION));
  return (
    <>
      <button type="button" onClick={() => { setDecisions([]); }}>
        answered elsewhere in the list
      </button>
      <DecisionReader decisions={decisions} openKey={openKey} onOpen={setOpenKey} />
    </>
  );
};

describe("a decision open in its dialog", () => {
  it("stays open when the list drops it, so the person's own answer never reads as the record going away", async () => {
    renderWithProviders(<Holder />);
    const dialog = await screen.findByRole("dialog");
    expect(within(dialog).getByTestId("decision-view")).toHaveTextContent("Keep the column name");
    fireEvent.click(screen.getByRole("button", { name: "answered elsewhere in the list", hidden: true }));
    expect(within(await screen.findByRole("dialog")).getByTestId("decision-view")).toHaveTextContent("Keep the column name");
    expect(screen.queryByText("This record is no longer in the list it was opened from.")).toBeNull();
  });
});

describe("a decision sent to a plan as a follow-up", () => {
  it("opens the plan its answer put the question in", () => {
    const followUp: ProjectDecision = {
      ...DECISION,
      status: "follow-up",
      state: DECISION_STATES.followUp,
      path: "runs/word-tools/inbox/decisions/show-a-tie-e2e4.md",
      text: "Show a tie?\n\n## Answer\n\nfollow-up by mina\n\n[Word tools](../../../../staging/plans/word-tools.md)",
    };
    renderWithProviders(<MemoryRouter><DecisionView decision={followUp} onAnswered={() => undefined} /></MemoryRouter>);
    expect(screen.getByRole("link", { name: "Word tools" })).toHaveAttribute("href", "/projects/p1/plans/word-tools");
  });
});
