import { ERROR_CODES, HTTP_STATUS } from "@contracts/api";
import type { ProjectsResponse } from "@contracts/projects";
import { ActionCatalog } from "@shared/catalog/catalog";
import { tableActionKey } from "@shared/table/CatalogTable";
import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { renderWithProviders } from "../../../test/render";
import { stubFetch } from "../../../test/fetch-stub";
import type { ProjectDecision } from "@shared/decisions/answer";
import { DecisionsList } from "./DecisionsList";
import { DecisionsPage } from "./DecisionsPage";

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

const PROJECTS: ProjectsResponse = {
  listPath: "/list",
  projects: [
    { id: "p1", name: "harbor", path: "/work/harbor", state: "ready" },
    { id: "p2", name: "keel", path: "/work/keel", state: "ready" },
  ],
};

const failedRead = () => Response.json({ error: ERROR_CODES.internal }, { status: HTTP_STATUS.internalError });

let sent: { url: string; body: unknown }[];

describe("the decisions list", () => {
  beforeEach(() => {
    sent = [];
    stubFetch(({ url, method, body }) => {
      if (method === "POST") sent.push({ url, body });
      return new Response(JSON.stringify({ decision: { ...DECISION, status: "approved" } }), { status: 200 });
    });
  });

  afterEach(() => vi.unstubAllGlobals());

  it("shows what the decision asks, and answers it by click", async () => {
    const catalog = new ActionCatalog();
    renderWithProviders(<DecisionsList tableId="decisions-p1" decisions={[DECISION]} showProject={false} />, { catalog });
    await userEvent.click(await screen.findByText("Keep the column name"));
    const view = await screen.findByTestId("decision-view");
    expect(within(view).getByTestId("decision-text").textContent).toBe("Renaming it would break the one reader.");
    const option = within(view).getByTestId("decision-option");
    expect(option.textContent).toContain("Default");
    expect(option.textContent).toContain("keep the heading.");
    expect(view.textContent).not.toContain("kept for tools");
    expect(view.textContent).not.toContain("**");
    await userEvent.type(screen.getByLabelText("Note (optional)"), "Fine.");
    await userEvent.click(screen.getByRole("button", { name: "Answer" }));
    await waitFor(() => { expect(sent).toEqual([{ url: "/api/projects/p1/decisions/k7qm", body: { answer: "approve", note: "Fine." } }]); });
  });

  it("answers a run of decisions one after another in full view, moving on to the next without leaving it", async () => {
    const second = { ...DECISION, id: "k2aa", title: "Keep the scheduled check", text: "Run it nightly?\n\n**Default:** keep the schedule.\n**Rollback:** turn the schedule off." };
    renderWithProviders(<DecisionsList tableId="decisions-p1" decisions={[DECISION, second]} showProject={false} />);
    await userEvent.click(await screen.findByRole("button", { name: `Full view: ${DECISION.title}` }));
    const full = await screen.findByTestId("record-full");
    expect(screen.getByTestId("record-place")).toHaveTextContent("1 of 2");
    expect(within(full).getByTestId("decision-status")).toHaveTextContent("Open");
    await userEvent.click(within(full).getByRole("button", { name: "Answer" }));
    await waitFor(() => { expect(sent).toEqual([{ url: "/api/projects/p1/decisions/k7qm", body: { answer: "approve" } }]); });

    // The next decision follows, with its own options and a fresh answer form.
    expect(await screen.findByRole("dialog", { name: second.title })).toBeInTheDocument();
    expect(screen.getByTestId("record-place")).toHaveTextContent("2 of 2");
    expect(screen.getAllByTestId("decision-option").map((option) => option.textContent)).toEqual(["Defaultkeep the schedule.", "Rollbackturn the schedule off."]);
    await userEvent.click(screen.getByRole("button", { name: "Answer" }));
    await waitFor(() => { expect(sent.map((call) => call.url)).toEqual(["/api/projects/p1/decisions/k7qm", "/api/projects/p1/decisions/k2aa"]); });
  });

  it("offers the table's own capabilities in the catalog", async () => {
    const catalog = new ActionCatalog();
    renderWithProviders(<DecisionsList tableId="decisions-p1" decisions={[DECISION]} showProject={false} />, { catalog });
    await screen.findByText("Keep the column name");
    await waitFor(() => { expect(catalog.list().map((entry) => entry.key)).toContain(tableActionKey("decisions-p1", "rows.read")); });
    expect(catalog.list().map((entry) => entry.key)).toEqual(expect.arrayContaining(["decision.answer", "decision.open"]));
    expect(catalog.describe(tableActionKey("decisions-p1", "rows.read"))?.jsonSchema).toBeDefined();
  });

  it("opens another decision with a fresh answer form after closing a draft", async () => {
    const second = { ...DECISION, id: "k2aa", title: "Keep the scheduled check" };
    renderWithProviders(<DecisionsList tableId="decisions-p1" decisions={[DECISION, second]} showProject={false} />);
    await userEvent.click(await screen.findByText(DECISION.title));
    const firstDrawer = await screen.findByRole("dialog", { name: DECISION.title });
    await userEvent.type(within(firstDrawer).getByLabelText("Note (optional)"), "A note for the first decision.");
    await userEvent.keyboard("{Escape}");

    await userEvent.click(screen.getByText(second.title));
    const secondDrawer = await screen.findByRole("dialog", { name: second.title });
    expect(within(secondDrawer).getByLabelText("Note (optional)")).toHaveValue("");
  });

  it("leaves a newer drawer open when a previous decision finishes saving", async () => {
    const second = { ...DECISION, id: "k2aa", title: "Keep the scheduled check" };
    let complete: (response: Response) => void = () => { throw new Error("the answer request is missing"); };
    const response = new Promise<Response>((resolve) => { complete = resolve; });
    const request = stubFetch(() => response);
    renderWithProviders(<DecisionsList tableId="decisions-p1" decisions={[DECISION, second]} showProject={false} />);
    await userEvent.click(await screen.findByText(DECISION.title));
    const firstDrawer = await screen.findByRole("dialog", { name: DECISION.title });
    await userEvent.click(within(firstDrawer).getByRole("button", { name: "Answer" }));
    await waitFor(() => { expect(request).toHaveBeenCalledTimes(1); });
    await userEvent.keyboard("{Escape}");
    await userEvent.click(screen.getByText(second.title));
    const secondDrawer = await screen.findByRole("dialog", { name: second.title });

    await act(async () => {
      complete(Response.json({ decision: { ...DECISION, status: "approved" } }));
      await response;
    });
    expect(secondDrawer).toBeInTheDocument();
  });
});

describe("the decisions page", () => {
  afterEach(() => vi.unstubAllGlobals());

  it("can retry when the project list fails to load", async () => {
    let projectsAvailable = false;
    stubFetch(({ url }) => {
      if (url === "/api/projects") return projectsAvailable ? Response.json(PROJECTS) : failedRead();
      return Response.json({ decisions: url.includes("/p1/") ? [DECISION] : [] });
    });
    renderWithProviders(<DecisionsPage />);

    const alert = await screen.findByRole("alert");
    projectsAvailable = true;
    await userEvent.click(within(alert).getByRole("button", { name: "Try again" }));
    expect(await screen.findByText(DECISION.title)).toBeInTheDocument();
  });

  it("shows decisions from projects that loaded while retrying a failed project", async () => {
    let keelAvailable = false;
    const keelDecision = { ...DECISION, id: "k2aa", title: "Keep the current schedule" };
    stubFetch(({ url }) => {
      if (url === "/api/projects") return Response.json(PROJECTS);
      if (url.includes("/p1/")) return Response.json({ decisions: [DECISION] });
      return keelAvailable ? Response.json({ decisions: [keelDecision] }) : failedRead();
    });
    renderWithProviders(<DecisionsPage />);

    const alert = await screen.findByRole("alert");
    expect(await screen.findByText(DECISION.title)).toBeInTheDocument();
    keelAvailable = true;
    await userEvent.click(within(alert).getByRole("button", { name: "Try again" }));
    expect(await screen.findByText(keelDecision.title)).toBeInTheDocument();
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });

  it("lets a decision create a follow-up in a plan from its own project after retrying the lookup", async () => {
    let plansAvailable = false;
    const keelDecision = { ...DECISION, id: "k2aa", title: "Keep the current schedule" };
    const planPaths: string[] = [];
    const answers: { url: string; body: unknown }[] = [];
    stubFetch(({ url, method, body }) => {
      if (method === "POST") {
        answers.push({ url, body });
        return Response.json({ decision: { ...keelDecision, status: "follow-up" } });
      }
      if (url === "/api/projects") return Response.json(PROJECTS);
      if (url.endsWith("/plans")) {
        planPaths.push(url);
        return plansAvailable
          ? Response.json({ plans: [{ key: "keel-maintenance", path: null, name: "Keel maintenance", contract: "", gates: [], items: [], record: null }] })
          : failedRead();
      }
      return Response.json({ decisions: url.includes("/p2/") ? [keelDecision] : [DECISION] });
    });
    renderWithProviders(<DecisionsPage />);
    await userEvent.click(await screen.findByText(keelDecision.title));
    const drawer = await screen.findByRole("dialog", { name: keelDecision.title });
    await userEvent.click(within(drawer).getByRole("combobox", { name: "Answer" }));
    await userEvent.click(await screen.findByRole("option", { name: "Add a follow-up to a plan" }));
    expect(await within(drawer).findByRole("button", { name: "Answer" })).toBeDisabled();

    const alert = await within(drawer).findByRole("alert");
    plansAvailable = true;
    await userEvent.click(within(alert).getByRole("button", { name: "Try again" }));
    await userEvent.click(await within(drawer).findByRole("combobox", { name: "Plan for the follow-up" }));
    await userEvent.click(await screen.findByRole("option", { name: "Keel maintenance" }));
    expect(planPaths).toEqual(["/api/projects/p2/plans", "/api/projects/p2/plans"]);
    await userEvent.click(await within(drawer).findByRole("button", { name: "Answer" }));
    await waitFor(() => { expect(answers).toEqual([{ url: "/api/projects/p2/decisions/k2aa", body: { answer: "follow-up", plan: "Keel maintenance" } }]); });
  });
});
