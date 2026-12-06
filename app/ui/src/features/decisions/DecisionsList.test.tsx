import { ActionCatalog } from "@shared/catalog/catalog";
import { tableActionKey } from "@shared/table/CatalogTable";
import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { renderWithProviders } from "../../../test/render";
import type { ProjectDecision } from "@shared/decisions/answer";
import { DecisionsList } from "./DecisionsList";

const DECISION: ProjectDecision = {
  id: "k7qm",
  title: "Keep the column name",
  kind: "decision",
  status: "open",
  run: "export-notes",
  item: "n2co",
  by: "",
  created: "2026-11-18 07:05 (UTC+04:00)",
  answered: "",
  notice: false,
  text: "Renaming it would break the one reader.\n\n<!-- kept for tools -->\n**Default:** keep the heading.",
  path: "inbox/decisions/keep-the-column-name-k7qm.md",
  receipt: null,
  projectId: "p1",
  projectName: "harbor",
};

let sent: { url: string; body: unknown }[];

describe("the decisions list", () => {
  beforeEach(() => {
    sent = [];
    vi.stubGlobal(
      "fetch",
      vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
        if (init?.method === "POST") sent.push({ url: String(input), body: JSON.parse(String(init.body)) });
        return new Response(JSON.stringify({ decision: { ...DECISION, status: "approved" } }), { status: 200 });
      }),
    );
  });

  afterEach(() => vi.unstubAllGlobals());

  it("shows what the decision asks, and answers it by click", async () => {
    const catalog = new ActionCatalog();
    renderWithProviders(<DecisionsList tableId="decisions-p1" decisions={[DECISION]} plans={[]} showProject={false} />, { catalog });
    await userEvent.click(await screen.findByText("Keep the column name"));
    expect((await screen.findByTestId("decision-text")).textContent).toBe("Renaming it would break the one reader.\n\n**Default:** keep the heading.");
    await userEvent.type(screen.getByLabelText("Note (optional)"), "Fine.");
    await userEvent.click(screen.getByRole("button", { name: "Answer" }));
    await waitFor(() => expect(sent).toEqual([{ url: "/api/projects/p1/decisions/k7qm", body: { answer: "approve", note: "Fine." } }]));
  });

  it("offers the table's own capabilities in the catalog", async () => {
    const catalog = new ActionCatalog();
    renderWithProviders(<DecisionsList tableId="decisions-p1" decisions={[DECISION]} plans={[]} showProject={false} />, { catalog });
    await screen.findByText("Keep the column name");
    await waitFor(() => expect(catalog.list().map((entry) => entry.key)).toContain(tableActionKey("decisions-p1", "rows.read")));
    expect(catalog.list().map((entry) => entry.key)).toEqual(expect.arrayContaining(["decision.answer", "decision.open"]));
    expect(catalog.describe(tableActionKey("decisions-p1", "rows.read"))?.jsonSchema).toBeDefined();
  });
});
