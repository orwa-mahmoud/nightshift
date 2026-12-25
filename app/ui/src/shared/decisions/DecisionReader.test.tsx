import { type Decision, DECISION_STATES } from "@contracts/plans";
import { fireEvent, screen, within } from "@testing-library/react";
import { useState } from "react";
import { MemoryRouter } from "react-router";
import { afterEach, describe, expect, it, vi } from "vitest";
import { stubFetch } from "../../../test/fetch-stub";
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
  computer: "",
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
  itemTitle: null, followUp: false, priority: null, tags: [],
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

describe("an answered decision", () => {
  it("shows the answers a later one replaced, and offers another one that names the draft it leaves in place", () => {
    const answered: ProjectDecision = {
      ...DECISION,
      status: "later",
      state: DECISION_STATES.later,
      path: "runs/word-tools/inbox/decisions/show-a-tie-e2e4.md",
      text: "Show a tie?\n\n## Answer\n\nrejected by mina\n\nToo wide.\n\n## Answer\n\nlater by mina\n\nPut off into the draft [Ties](../../../../staging/drafts/ties-ab12.md).",
    };
    renderWithProviders(<MemoryRouter><DecisionView decision={answered} onAnswered={() => undefined} /></MemoryRouter>);
    expect(screen.getByTestId("decision-text")).toHaveTextContent(/^Show a tie\?$/);
    expect(screen.getByTestId("earlier-answers")).toHaveTextContent("Too wide.");
    fireEvent.click(screen.getByRole("button", { name: "Change the answer" }));
    expect(screen.getByTestId("decision-change")).toHaveTextContent('It already made the draft "Ties".');
    expect(within(screen.getByTestId("decision-change")).getByRole("button", { name: "Do later", pressed: true })).toBeInTheDocument();
  });
});

describe("a decision sent to a plan as a follow-up", () => {
  it.each(["../../plans/word-tools/punch-list.md#a1b2", "../../../../staging/plans/word-tools.md"])("opens the plan its answer put the question in, linked as %s", (written) => {
    const followUp: ProjectDecision = {
      ...DECISION,
      status: "follow-up",
      state: DECISION_STATES.followUp,
      path: "runs/word-tools/inbox/decisions/show-a-tie-e2e4.md",
      text: `Show a tie?\n\n## Answer\n\nfollow-up by mina\n\n[Word tools](${written})`,
    };
    renderWithProviders(<MemoryRouter><DecisionView decision={followUp} onAnswered={() => undefined} /></MemoryRouter>);
    expect(screen.getByRole("link", { name: "Word tools" })).toHaveAttribute("href", "/projects/p1/plans/word-tools");
  });
});

describe("rejecting a decision", () => {
  afterEach(() => { vi.unstubAllGlobals(); });

  const labels = { priorities: [], tags: [] };

  it("asks where the correction goes when the shift has finished", () => {
    stubFetch(({ url }) => (url.endsWith("/labels") ? Response.json(labels) : Response.json({ plans: [] })));
    const finished: ProjectDecision = { ...DECISION, path: "shifts/export-notes/inbox/decisions/keep-the-column-name-k7qm.md", shiftFinished: true };
    renderWithProviders(<MemoryRouter><DecisionView decision={finished} onAnswered={() => undefined} /></MemoryRouter>);
    fireEvent.click(screen.getByRole("button", { name: "Reject" }));
    expect(screen.getByRole("button", { name: "Add the correction to a plan" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Add it to the drafts" })).toBeInTheDocument();
  });

  it("asks nothing extra when the shift still runs", () => {
    stubFetch(({ url }) => (url.endsWith("/labels") ? Response.json(labels) : Response.json({ plans: [] })));
    const running: ProjectDecision = { ...DECISION, path: "shifts/export-notes/inbox/decisions/keep-the-column-name-k7qm.md", shiftFinished: false };
    renderWithProviders(<MemoryRouter><DecisionView decision={running} onAnswered={() => undefined} /></MemoryRouter>);
    fireEvent.click(screen.getByRole("button", { name: "Reject" }));
    expect(screen.queryByRole("button", { name: "Add the correction to a plan" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Add it to the drafts" })).toBeNull();
  });
});
