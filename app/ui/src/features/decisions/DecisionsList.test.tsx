import { ERROR_CODES, HTTP_STATUS } from "@contracts/api";
import { ANSWER_ACTION, PERSON_CLICK_HEADER } from "@contracts/delegation";
import { RECEIPT_STATUSES } from "@contracts/catalog";
import { type Decision, DECISION_QUERY, DECISION_STATES } from "@contracts/plans";
import { type MigrateRequest, PROJECT_PATHS, type ProjectsResponse } from "@contracts/projects";
import type { ConversationWays } from "@contracts/sharing";
import { ActionCatalog } from "@shared/catalog/catalog";
import { clickCall } from "@shared/catalog/context";
import { tableActionKey } from "@shared/table/CatalogTable";
import { PageMenu, PageMenuProvider, usePageMenuRegistry } from "@shared/ui/PageActions";
import { useQueryClient } from "@tanstack/react-query";
import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { createMemoryRouter, RouterProvider } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { renderWithProviders } from "../../../test/render";
import { holdRequests, type StubRequest, stubFetch } from "../../../test/fetch-stub";
import { DecisionActions } from "./DecisionActions";
import { DecisionsList } from "./DecisionsList";
import { DecisionsPage } from "./DecisionsPage";
import { DecisionsPanel } from "./DecisionsPanel";
import { useWaitingDecisions } from "./queries";
import { openSearch } from "../../../test/open-search";

const DECISION: Decision = {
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
  text: "Renaming it would break the one reader.\n\n<!-- kept for tools -->\n**Default:** keep the heading.",
  path: "inbox/decisions/keep-the-column-name-k7qm.md",
  receipt: null, ask: null, itemTitle: null, followUp: false, priority: null, tags: [],
};

const SECOND: Decision = { ...DECISION, id: "k2aa", title: "Keep the scheduled check", text: "Run it nightly?\n\n**Default:** keep the schedule.\n**Rollback:** turn the schedule off." };
const APPROVED: Decision = { ...DECISION, id: "a1pp", title: "Ship the export", status: "approved", state: DECISION_STATES.approved, shift: "tidy-logs", by: "Mina", computer: "laptop", answered: "2026-11-19 09:00 (UTC+04:00) — ship it tonight", answeredAt: "2026-11-19 09:00 (UTC+04:00)", answer: "ship it tonight" };
const IGNORED: Decision = { ...DECISION, id: "i9gn", title: "Rename the folder", status: "ignored", state: DECISION_STATES.ignored, shift: "tidy-logs", by: "Sam", answered: "", answeredAt: "", answer: "" };
const NOTICE: Decision = { ...DECISION, id: "n0tc", title: "[notice] the shift was revived", status: "", state: DECISION_STATES.open, notice: true };
const DISMISSED: Decision = { ...NOTICE, id: "n1ds", status: "ignored", state: DECISION_STATES.ignored };
const FILED: Decision = { ...NOTICE, id: "n2fl", archived: true };
const IN_OLD_LIST: Decision = { ...DECISION, id: "o3ld", title: "Keep the short names", shift: "tidy-logs", item: "", created: "", archived: true, text: "", path: "archive/2026-03-02-tidy-logs/inbox/parking-lot.md" };

const PROJECTS: ProjectsResponse = {
  listPath: "/list",
  projects: [
    { id: "p1", name: "harbor", path: "/work/harbor", records: ".nightshift", state: "ready" },
    { id: "p2", name: "keel", path: "/work/keel", records: ".nightshift", state: "ready" },
  ],
};

const failedRead = () => Response.json({ error: ERROR_CODES.internal }, { status: HTTP_STATUS.internalError });

const label = (key: string, name: string) => ({ key, name, when: "", color: "red", hidden: false });
const LABELS = { priorities: [label("critical", "Critical"), label("high", "High"), label("low", "Low")], tags: [label("docs", "Docs")] };

/** A project's decisions as the server answers a request for them: by kind, state, shift, who answered and words. */
const answered = (records: readonly Decision[], url: string): Response => {
  if (url.endsWith("/labels")) return Response.json(LABELS);
  const query = new URL(url, "http://app.test").searchParams;
  const states = (query.get(DECISION_QUERY.state) ?? "").split(",").filter((state) => state !== "");
  const kind = query.get(DECISION_QUERY.kind);
  const words = (query.get(DECISION_QUERY.words) ?? "").toLowerCase();
  const wanted = records.filter(
    (record) =>
      (kind === null || (kind === "notice") === record.notice) &&
      (states.length === 0 || states.includes(record.state)) &&
      ((query.get(DECISION_QUERY.shift) ?? "") === "" || record.shift === query.get(DECISION_QUERY.shift)) &&
      ((query.get(DECISION_QUERY.decidedBy) ?? "") === "" || record.decidedBy === query.get(DECISION_QUERY.decidedBy)) &&
      ((query.get(DECISION_QUERY.by) ?? "") === "" || record.by === query.get(DECISION_QUERY.by)) &&
      (words === "" || `${record.title} ${record.text} ${record.answer}`.toLowerCase().includes(words)),
  );
  return Response.json({ decisions: wanted });
};

let sent: { url: string; body: unknown }[];
let asked: string[];
/** Whether each answer came marked as the person's own click. */
let clicked: boolean[];

/** A server with `records` in the first project and none in the second. */
const serve = (records: readonly Decision[]) => ({ url, method, body, headers }: StubRequest): Response => {
  if (method === "POST") {
    if (!url.endsWith("/labels")) clicked.push(headers.has(PERSON_CLICK_HEADER));
    // Every answer is named, so the first one to a decision stays; the name itself is the window's own.
    const { submission, ...rest } = body as { submission?: string };
    if (!url.endsWith("/labels")) expect(submission).toBeTruthy();
    sent.push({ url, body: rest });
    return Response.json({ decision: { ...DECISION, status: "approved", state: DECISION_STATES.approved } });
  }
  if (url === "/api/projects") return Response.json(PROJECTS);
  if (url.endsWith("/labels")) return Response.json(LABELS);
  if (url.includes("/decisions")) {
    asked.push(url);
    return answered(url.includes("/p1/") ? records : [], url);
  }
  return Response.json({});
};

const open = (path: string, element: React.ReactNode, catalog?: ActionCatalog) => {
  const router = createMemoryRouter([{ path: "/decisions", element: <><DecisionActions beside={() => undefined} />{element}</> }], { initialEntries: [path] });
  renderWithProviders(<RouterProvider router={router} />, catalog === undefined ? {} : { catalog });
  return router;
};

/** Reads every list again, as a change of the project's records does. */
const Reread = () => {
  const client = useQueryClient();
  return <button type="button" onClick={() => { void client.invalidateQueries(); }}>Read again</button>;
};

/** A page under the frame's menu of actions. */
const WithMenu = ({ children }: Readonly<{ children: React.ReactNode }>) => {
  const menu = usePageMenuRegistry();
  return (
    <>
      {menu.count > 0 && <PageMenu entries={menu.entries} />}
      <PageMenuProvider value={menu.registry}>{children}</PageMenuProvider>
    </>
  );
};

/** The count the menu shows beside Decisions. */
const Waiting = () => <output>{useWaitingDecisions()}</output>;

/** Each card's title: the button that opens the card, the first of its buttons. */
const titles = (): string[] => screen.queryAllByTestId("decision-card").map((card) => within(card).queryAllByRole("button")[0]?.textContent ?? "");

/** The open decision's dialog, once it shows the decision titled `title`; the dialog's own heading is short. */
const decisionDialog = async (title: string): Promise<HTMLElement> => {
  const dialog = await screen.findByRole("dialog");
  await waitFor(() => { expect(within(dialog).getByTestId("decision-view")).toHaveTextContent(title); });
  return dialog;
};

describe("the decisions list", () => {
  beforeEach(() => {
    sent = [];
    clicked = [];
    asked = [];
    stubFetch(serve([DECISION, SECOND, APPROVED, IGNORED, NOTICE]));
  });

  afterEach(() => vi.unstubAllGlobals());

  it("answers every open decision the list shows, once the person has read which ones", async () => {
    open("/decisions?q=scheduled", <DecisionsList tableId="decisions-p1" projectId="p1" showProject={false} />);
    await waitFor(() => { expect(titles()).toEqual([SECOND.title]); });
    // One decision has its own buttons; the answer for all is offered from two.
    expect(screen.queryByRole("button", { name: "Approve all" })).toBeNull();
    await userEvent.clear(screen.getByRole("textbox", { name: "Search" }));
    await userEvent.click(await screen.findByRole("button", { name: "Approve all" }));
    expect(sent).toEqual([]);
    const dialog = await screen.findByRole("dialog");
    expect(dialog).toHaveTextContent(DECISION.title);
    expect(dialog).toHaveTextContent(SECOND.title);
    await userEvent.click(within(dialog).getByRole("button", { name: /^Approve/ }));
    await waitFor(() => { expect(sent.map(({ url }) => url.split("/").find((part) => part === DECISION.id || part === SECOND.id)).sort()).toEqual([SECOND.id, DECISION.id].sort()); });
    expect(sent.every(({ body }) => (body as { answer: string }).answer === "approve")).toBe(true);
  });

  it.each([
    { where: "a project's decisions", page: <DecisionsPanel projectId="p1" /> },
    { where: "every project's decisions", page: <DecisionsPage /> },
  ])("answers from the page's menu only the open decisions the filters leave, in $where", async ({ page }) => {
    const other: Decision = { ...DECISION, id: "z9zz", title: "Drop the old flag", text: "Nobody sets it." };
    stubFetch(serve([DECISION, SECOND, other, APPROVED]));
    open("/decisions?state=all&q=keep", <WithMenu>{page}</WithMenu>);
    await userEvent.click(await screen.findByRole("button", { name: "More actions" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Ignore all" }));
    const dialog = await screen.findByRole("dialog");
    expect(dialog).toHaveTextContent(DECISION.title);
    expect(dialog).toHaveTextContent(SECOND.title);
    expect(dialog).not.toHaveTextContent(other.title);
    expect(sent).toEqual([]);
    await userEvent.click(within(dialog).getByRole("button", { name: /^Close as ignored/ }));
    await waitFor(() => { expect(sent.map(({ url }) => url).sort()).toEqual([`/api/projects/p1/decisions/${SECOND.id}`, `/api/projects/p1/decisions/${DECISION.id}`]); });
    expect(sent.every(({ body }) => (body as { answer: string }).answer === "ignore")).toBe(true);
  });

  it("goes one by one, from the page's menu, through the open decisions the filters leave", async () => {
    sessionStorage.clear();
    stubFetch(serve([DECISION, SECOND, { ...DECISION, id: "z9zz", title: "Drop the old flag", text: "Nobody sets it." }]));
    open("/decisions?q=keep", <WithMenu><DecisionsPage /></WithMenu>);
    await userEvent.click(await screen.findByRole("button", { name: "More actions" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Go one by one" }));
    expect(await screen.findByTestId("one-by-one-left")).toHaveTextContent("2 left");
  });

  it("answers only the decisions the dialog named, not one that came while it was open", async () => {
    let listed = [DECISION, SECOND];
    stubFetch((request) => serve(listed)(request));
    open("/decisions", <><Reread /><DecisionsList tableId="decisions-p1" projectId="p1" showProject={false} /></>);
    await userEvent.click(await screen.findByRole("button", { name: "Approve all" }));
    const dialog = within(await screen.findByRole("dialog"));
    listed = [...listed, { ...DECISION, id: "z9zz", title: "Drop the old flag", text: "Nobody sets it." }];
    fireEvent.click(screen.getByRole("button", { name: "Read again", hidden: true }));
    await waitFor(() => { expect(titles()).toHaveLength(3); });
    expect(dialog.queryByText("Drop the old flag")).toBeNull();
    await userEvent.click(dialog.getByRole("button", { name: "Approve · 2" }));
    await waitFor(() => { expect(screen.queryByRole("dialog")).toBeNull(); });
    expect(sent.map(({ url }) => url).sort()).toEqual([`/api/projects/p1/decisions/${SECOND.id}`, `/api/projects/p1/decisions/${DECISION.id}`]);
  });

  it("says why when Nightshift refuses the answers, and keeps the decisions open", async () => {
    stubFetch((request) => (request.method === "POST" ? Response.json({ error: ERROR_CODES.nsRefused, detail: "No Git user name." }, { status: HTTP_STATUS.conflict }) : serve([DECISION, SECOND])(request)));
    open("/decisions", <DecisionsList tableId="decisions-p1" projectId="p1" showProject={false} />);
    await userEvent.click(await screen.findByRole("button", { name: "Approve all" }));
    await userEvent.click(within(await screen.findByRole("dialog")).getByRole("button", { name: /^Approve/ }));
    expect(await screen.findByRole("alert")).toHaveTextContent("No Git user name.");
    expect(titles()).toHaveLength(2);
  });

  it("lists only the notices nobody dismissed and no archive took, and dismisses one", async () => {
    const sent: unknown[] = [];
    stubFetch((request) => {
      if (request.method !== "POST") return serve([DECISION, NOTICE, DISMISSED, FILED])(request);
      sent.push({ url: request.url, body: request.body });
      return Response.json({ decision: DISMISSED });
    });
    open("/decisions", <DecisionsList tableId="decisions-p1" projectId="p1" showProject={false} />);
    const notices = await screen.findByTestId("decision-notices");
    await userEvent.click(within(notices).getByRole("button", { name: /Notices/ }));
    expect(within(notices).getAllByTestId("decision-notice")).toHaveLength(1);
    await userEvent.click(await within(notices).findByRole("button", { name: "Dismiss" }));
    await waitFor(() => { expect(sent).toEqual([{ url: "/api/projects/p1/decisions/n0tc", body: { answer: "dismiss" } }]); });
  });

  it("keeps every other project's decisions when one project cannot be read, and names that one", async () => {
    stubFetch((request) => (request.url.startsWith("/api/projects/p2/decisions") ? Response.json({ error: ERROR_CODES.unknownProject }, { status: HTTP_STATUS.notFound }) : serve([DECISION])(request)));
    open("/decisions", <DecisionsPage />);
    expect(await screen.findByText("The decisions of these projects could not be read: keel")).toBeInTheDocument();
    expect(screen.getByText("Keep the column name")).toBeInTheDocument();
  });

  it("opens the conversation a notice names by its label, and says so when it ran on another computer", async () => {
    const revived = (id: string, label: string): Decision => ({ ...NOTICE, id, title: `[notice] the shift was revived: ns conversation ${label}` });
    const ways: ConversationWays = { label: "5c0e8a1f", agents: [{ host: "claude", title: "Claude Code", ways: ["claude --resume 5c0e8a1f-6a2b-4c3d-9e4f-0a1b2c3d4e5f"] }] };
    stubFetch((request) => {
      if (request.url === "/api/projects/p1/conversations/5c0e8a1f") return Response.json(ways);
      if (request.url === "/api/projects/p1/conversations/91d2b3c4") return Response.json({ label: "91d2b3c4", agents: [] } satisfies ConversationWays);
      return serve([DECISION, revived("n3ow", "5c0e8a1f"), revived("n4el", "91d2b3c4")])(request);
    });
    open("/decisions", <DecisionsList tableId="decisions-p1" projectId="p1" showProject={false} />);
    await userEvent.click(within(await screen.findByTestId("decision-notices")).getByRole("button", { name: /Notices/ }));
    for (const show of await screen.findAllByRole("button", { name: "How to open the conversation" })) await userEvent.click(show);
    expect(await screen.findByText("claude --resume 5c0e8a1f-6a2b-4c3d-9e4f-0a1b2c3d4e5f")).toBeInTheDocument();
    expect(await screen.findByText("This conversation ran on another computer, and it opens only there.")).toBeInTheDocument();
  });

  it("shows the open decisions first, every state on one click, and keeps the choice in the address", async () => {
    const router = open("/decisions", <DecisionsList tableId="decisions-p1" projectId="p1" showProject={false} />);
    await waitFor(() => { expect(titles().sort()).toEqual([DECISION.title, SECOND.title].sort()); });
    // The notice sits apart, never among the decisions, whatever its status says.
    const notices = screen.getByTestId("decision-notices");
    await userEvent.click(within(notices).getByRole("button", { name: /Notices/ }));
    expect(within(notices).getByTestId("decision-notice")).toHaveTextContent("The shift was revived");

    await userEvent.click(screen.getByRole("button", { name: "Filter" }));
    await userEvent.click(await screen.findByRole("radio", { name: "All" }));
    await waitFor(() => { expect(titles()).toHaveLength(4); });
    expect(router.state.location.search).toBe("?state=all");

    await userEvent.click(screen.getByRole("radio", { name: "Approved" }));
    await waitFor(() => { expect(titles()).toEqual([APPROVED.title]); });
    expect(router.state.location.search).toBe("?state=approved");
    // Back to the default leaves the address clean.
    await userEvent.click(screen.getByRole("radio", { name: "Open" }));
    await waitFor(() => { expect(router.state.location.search).toBe(""); });
  });

  it("opens the view a link names, and names each decision's state, who answered, when, and what was said", async () => {
    open("/decisions?state=all&by=Mina", <DecisionsList tableId="decisions-p1" projectId="p1" showProject={false} />);
    await waitFor(() => { expect(titles()).toEqual([APPROVED.title]); });
    const card = screen.getByTestId("decision-card");
    expect(card).toHaveAttribute("data-state", "approved");
    expect(within(card).getByTestId("decision-state")).toHaveTextContent("Approved");
    expect(card).toHaveTextContent("by Mina (laptop)");
    expect(within(card).getByTestId("decision-answer-text")).toHaveTextContent("ship it tonight");
    // An answered decision offers no answer.
    expect(within(card).queryByRole("button", { name: "Approve" })).toBeNull();
  });

  it("says who made each decision, marks what nobody confirmed, and leaves only an agent's own on request", async () => {
    const agent = { recordedBy: "Claude Code (Opus 5.6)" };
    stubFetch(serve([
      { ...DECISION, id: "d1", title: "One: a default", decidedBy: "agent", how: "nobody-asked", ...agent },
      { ...APPROVED, id: "d2", title: "Two: said in a chat", decidedBy: "person", how: "asked", forPerson: "Mina", ...agent },
      { ...APPROVED, id: "d3", title: "Three: approved since", decidedBy: "agent", how: "nobody-asked", confirmedBy: "Mina", ...agent },
      { ...APPROVED, id: "d4", title: "Four: from before" },
    ]));
    open("/decisions?state=all", <DecisionsList tableId="decisions" showProject />);
    const cards = async () => Object.fromEntries((await screen.findAllByTestId("decision-card")).map((card) => [["One", "Two", "Three", "Four"].find((start) => card.textContent.includes(`${start}:`)) ?? "", within(card).queryByTestId("decided-by")]));
    const all = await cards();
    expect(all.One).toHaveTextContent(/Claude Code \(Opus 5\.6\).*Not confirmed/);
    expect(all.Two).toHaveTextContent(/Mina.*Claude Code \(Opus 5\.6\)/);
    expect(all.Three).toHaveTextContent(/Claude Code \(Opus 5\.6\).*Mina/);
    expect(all.Three).not.toHaveTextContent("Not confirmed");
    expect(all.Four).toBeNull();
    await userEvent.click(screen.getByRole("button", { name: "Filter" }));
    await userEvent.click(await screen.findByRole("radio", { name: "An agent" }));
    await waitFor(async () => { expect(Object.keys(await cards()).sort()).toEqual(["One", "Three"]); });
  });

  it("says an answer's time was not recorded instead of inventing one", async () => {
    open("/decisions?state=ignored", <DecisionsList tableId="decisions-p1" projectId="p1" showProject={false} />);
    await waitFor(() => { expect(titles()).toEqual([IGNORED.title]); });
    expect(screen.getByTestId("decision-card")).toHaveTextContent("answered, time not recorded");
  });

  it("asks the server for the words typed, and keeps them in the address", async () => {
    const router = open("/decisions?state=all", <DecisionsList tableId="decisions-p1" projectId="p1" showProject={false} />);
    await waitFor(() => { expect(titles()).toHaveLength(4); });
    await userEvent.type(await openSearch("Search"), "tonight");
    await waitFor(() => { expect(titles()).toEqual([APPROVED.title]); });
    expect(new URLSearchParams(router.state.location.search).get("q")).toBe("tonight");
    expect(asked.some((url) => new URL(url, "http://app.test").searchParams.get(DECISION_QUERY.words) === "tonight")).toBe(true);
  });

  it("groups the list by shift or by state, under a heading for each", async () => {
    open("/decisions?state=all&group=shift", <DecisionsList tableId="decisions-p1" projectId="p1" showProject={false} />);
    await waitFor(() => { expect(screen.getAllByTestId("decision-group").map((group) => group.getAttribute("data-group"))).toEqual(["export-notes", "tidy-logs"]); });
    const tidy = screen.getAllByTestId("decision-group")[1];
    if (tidy === undefined) throw new Error("the second group is missing");
    expect(within(tidy).getAllByTestId("decision-card").map((card) => card.getAttribute("data-state")).sort()).toEqual(["approved", "ignored"]);
  });

  it("approves an open decision from its card in one click", async () => {
    open("/decisions", <DecisionsList tableId="decisions-p1" projectId="p1" showProject={false} />);
    const card = (await screen.findAllByTestId("decision-card")).find((candidate) => candidate.textContent.includes(DECISION.title));
    if (card === undefined) throw new Error("the decision's card is missing");
    await userEvent.click(within(card).getByRole("button", { name: "Approve" }));
    await waitFor(() => { expect(sent).toEqual([{ url: "/api/projects/p1/decisions/k7qm", body: { answer: "approve" } }]); });
    // Approving from the card opens nothing.
    expect(screen.queryByTestId("decision-view")).toBeNull();
  });

  it("lists a decision filed open with its shift under every state and under that shift, not among the open ones", async () => {
    stubFetch(serve([DECISION, IN_OLD_LIST]));
    const waiting = open("/decisions", <DecisionsList tableId="decisions-p1" projectId="p1" showProject={false} />);
    expect(await screen.findAllByTestId("decision-card")).toHaveLength(1);
    await act(() => waiting.navigate("/decisions?state=all"));
    await waitFor(() => { expect(screen.getAllByTestId("decision-card")).toHaveLength(2); });
  });

  it("gives a decision in the list of an archived shift a file, and then takes its answer", async () => {
    let records: readonly Decision[] = [IN_OLD_LIST];
    const applied: boolean[] = [];
    stubFetch((request) => {
      if (request.url !== PROJECT_PATHS.migrate) return serve(records)(request);
      const { apply } = request.body as MigrateRequest;
      applied.push(apply);
      if (apply) records = [{ ...IN_OLD_LIST, path: "archive/2026-03-02-tidy-logs/inbox/decisions/keep-the-short-names-o3ld.md" }];
      return Response.json({ done: apply, able: true, atWork: [], moves: 0, settings: 0, links: 0, decisions: 1, snags: 0, copies: [], said: "  decision  a (new)", project: PROJECTS.projects[0] });
    });
    open("/decisions?state=all", <DecisionsList tableId="decisions-p1" projectId="p1" showProject={false} />);
    const card = await screen.findByTestId("decision-card");
    expect(within(card).queryByRole("button", { name: "Approve" })).toBeNull();
    await userEvent.click(within(card).getByRole("button", { name: IN_OLD_LIST.title }));
    const dialog = await decisionDialog(IN_OLD_LIST.title);
    expect(within(dialog).queryByTestId("decision-answer")).toBeNull();
    await userEvent.click(within(dialog).getByRole("button", { name: "Migrate" }));
    const asking = await screen.findByRole("dialog", { name: "Migrate harbor?" });
    expect(await within(asking).findByText("Decisions that get files of their own: 1")).toBeInTheDocument();
    expect(applied).toEqual([false]);
    await userEvent.click(within(asking).getByRole("button", { name: "Migrate" }));
    expect(await screen.findByTestId("decision-answer")).toBeInTheDocument();
    expect(applied).toEqual([false, true]);
  });

  it("does not count a decision filed open with its shift among those that wait", async () => {
    stubFetch(serve([DECISION, SECOND, IN_OLD_LIST]));
    open("/decisions", <Waiting />);
    await waitFor(() => { expect(screen.getByRole("status")).toHaveTextContent("2"); });
  });

  it("says what an answer came to once the open list lets go of it, and opens it to change the answer", async () => {
    let records: readonly Decision[] = [DECISION, SECOND];
    stubFetch((request) => {
      if (request.method === "POST" && request.url.endsWith(DECISION.id)) records = [{ ...DECISION, status: "approved", state: DECISION_STATES.approved, by: "Mina" }, SECOND];
      return serve(records)(request);
    });
    open("/decisions", <DecisionsList tableId="decisions-p1" projectId="p1" showProject={false} />);
    await waitFor(() => { expect(titles()).toHaveLength(2); });
    const card = screen.getAllByTestId("decision-card").find((candidate) => candidate.textContent.includes(DECISION.title));
    if (card === undefined) throw new Error("the decision's card is missing");
    await userEvent.click(within(card).getByRole("button", { name: "Approve" }));
    const saved = await screen.findByTestId("decision-saved");
    expect(saved).toHaveTextContent(`Approved${DECISION.title}`);
    expect(titles()).toEqual([SECOND.title]);
    await userEvent.click(within(saved).getByRole("button", { name: "Change the answer" }));
    expect(within(await decisionDialog(DECISION.title)).getByRole("button", { name: "Change the answer" })).toBeInTheDocument();
  });

  it("does not say that nothing waits when a search hides what does", async () => {
    open("/decisions?q=nowhere", <DecisionsList tableId="decisions-p1" projectId="p1" showProject={false} />);
    expect(await screen.findByText("No decision matches what you chose.")).toBeInTheDocument();
  });

  it("narrows by several priorities and tags, the ones with none among them, and puts the most urgent first", async () => {
    const low = { ...DECISION, id: "lo1w", title: "Low one", priority: "low", tags: ["docs"] };
    const high = { ...DECISION, id: "hi1h", title: "High one", priority: "high" };
    // A label its catalog let go of still shows by its key, after the ones the catalog orders.
    const gone = { ...DECISION, id: "go1n", title: "Old label", priority: "someday" };
    const none = { ...DECISION, id: "no1n", title: "Unranked one" };
    stubFetch(serve([none, gone, low, high]));
    const router = open("/decisions?sort=priority", <DecisionsList tableId="decisions-p1" projectId="p1" showProject={false} />);
    await waitFor(() => { expect(titles()).toEqual(["High one", "Low one", "Old label", "Unranked one"]); });
    expect(screen.getByText("someday")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Filter" }));
    await userEvent.click(await screen.findByRole("combobox", { name: "Priorities" }));
    await userEvent.click(await screen.findByRole("option", { name: "High" }));
    await userEvent.click(await screen.findByRole("option", { name: "Not set" }));
    await waitFor(() => { expect(titles()).toEqual(["High one", "Unranked one"]); });
    expect(new URLSearchParams(router.state.location.search).get("priority")).toBe("high,-");
  });

  it("changes a decision's priority where it is listed", async () => {
    stubFetch(serve([{ ...DECISION, priority: "low" }]));
    open("/decisions", <DecisionsList tableId="decisions-p1" projectId="p1" showProject={false} />);
    await userEvent.click(await screen.findByRole("button", { name: "Priority: Low. Change it" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Critical" }));
    await waitFor(() => { expect(sent).toEqual([{ url: "/api/projects/p1/decisions/k7qm/labels", body: { priority: "critical" } }]); });
    expect(screen.queryByTestId("decision-view")).toBeNull();
  });

  it("puts an open decision off from its card in one click, and a group of them after asking", async () => {
    open("/decisions", <DecisionsList tableId="decisions-p1" projectId="p1" showProject={false} />);
    const card = (await screen.findAllByTestId("decision-card")).find((candidate) => candidate.textContent.includes(DECISION.title));
    if (card === undefined) throw new Error("the decision's card is missing");
    await userEvent.click(within(card).getByRole("button", { name: "Later" }));
    await waitFor(() => { expect(sent).toEqual([{ url: "/api/projects/p1/decisions/k7qm", body: { answer: "later" } }]); });
    expect(screen.queryByTestId("decision-view")).toBeNull();
    sent = [];
    await userEvent.click(screen.getByRole("button", { name: "Do all later" }));
    expect(sent).toEqual([]);
    await userEvent.click(within(await screen.findByRole("dialog")).getByRole("button", { name: /^Do later/ }));
    await waitFor(() => { expect(sent.map(({ body }) => body)).toEqual([{ answer: "later" }, { answer: "later" }]); });
  });

  it("rejects from a card by opening the decision to say why, and sends the reason with it", async () => {
    open("/decisions", <DecisionsList tableId="decisions-p1" projectId="p1" showProject={false} />);
    const card = (await screen.findAllByTestId("decision-card")).find((candidate) => candidate.textContent.includes(DECISION.title));
    if (card === undefined) throw new Error("the decision's card is missing");
    await userEvent.click(within(card).getByRole("button", { name: "Reject" }));
    const view = await screen.findByTestId("decision-view");
    expect(sent).toEqual([]);
    await userEvent.type(within(view).getByLabelText("Why (optional, the shift reads this)"), "The reader still needs the old name.");
    await userEvent.click(within(view).getByRole("button", { name: "Reject the default" }));
    await waitFor(() => { expect(sent).toEqual([{ url: "/api/projects/p1/decisions/k7qm", body: { answer: "reject", note: "The reader still needs the old name." } }]); });
  });

  it("steps through the answers with Tab and picks one with Enter", async () => {
    open("/decisions", <DecisionsList tableId="decisions-p1" projectId="p1" showProject={false} />);
    await userEvent.click(await screen.findByText("Keep the column name"));
    const view = await screen.findByTestId("decision-view");
    within(view).getByRole("button", { name: "Approve the default" }).focus();
    await userEvent.tab();
    expect(within(view).getByRole("button", { name: "Reject" })).toHaveFocus();
    await userEvent.keyboard("{Enter}");
    expect(within(view).getByRole("button", { name: "Reject" })).toHaveAttribute("aria-pressed", "true");
    await userEvent.tab({ shift: true });
    expect(within(view).getByRole("button", { name: "Approve the default" })).toHaveFocus();
  });

  it("shows what the decision asks, and answers it by click", async () => {
    open("/decisions", <DecisionsList tableId="decisions-p1" projectId="p1" showProject={false} />);
    await userEvent.click(await screen.findByText("Keep the column name"));
    const view = await screen.findByTestId("decision-view");
    expect(within(view).getByTestId("decision-text").textContent).toBe("Renaming it would break the one reader.");
    const option = within(view).getByTestId("decision-applied");
    expect(option.textContent).toContain("Default");
    expect(option.textContent).toContain("keep the heading.");
    expect(view.textContent).not.toContain("kept for tools");
    expect(view.textContent).not.toContain("**");
    await userEvent.type(screen.getByLabelText("Note (optional)"), "Fine.");
    await userEvent.click(within(view).getByRole("button", { name: "Approve" }));
    await waitFor(() => { expect(sent).toEqual([{ url: "/api/projects/p1/decisions/k7qm", body: { answer: "approve", note: "Fine." } }]); });
  });

  it("answers a run of decisions one after another in full view, moving on to the next without leaving it", async () => {
    stubFetch(serve([DECISION, SECOND]));
    open("/decisions?order=asc&sort=title", <DecisionsList tableId="decisions-p1" projectId="p1" showProject={false} />);
    await userEvent.click(await screen.findByRole("button", { name: `Full view: ${DECISION.title}` }));
    const full = await screen.findByTestId("record-full");
    expect(screen.getByTestId("record-place")).toHaveTextContent("1 of 2");
    expect(within(full).getByTestId("decision-status")).toHaveTextContent("Open");
    await userEvent.click(within(full).getByRole("button", { name: "Approve" }));
    await waitFor(() => { expect(sent).toEqual([{ url: "/api/projects/p1/decisions/k7qm", body: { answer: "approve" } }]); });

    // The next decision follows, with its own options and a fresh answer form.
    await decisionDialog(SECOND.title);
    expect(screen.getByTestId("decision-applied")).toHaveTextContent("keep the schedule.");
    expect(screen.getAllByTestId("decision-option").map((option) => option.textContent)).toEqual(["Rollbackturn the schedule off."]);
    await userEvent.click(within(await decisionDialog(SECOND.title)).getByRole("button", { name: "Approve" }));
    await waitFor(() => { expect(sent.map((call) => call.url)).toEqual(["/api/projects/p1/decisions/k7qm", "/api/projects/p1/decisions/k2aa"]); });
  });

  it("opens the decision a link names, once, and closing it leaves the list", async () => {
    stubFetch(serve([DECISION, SECOND]));
    open("/decisions?highlight=decision%3Ak2aa", <DecisionsList tableId="decisions-p1" projectId="p1" showProject={false} />);
    const view = await decisionDialog(SECOND.title);
    await userEvent.click(within(view).getByRole("button", { name: "Close" }));
    await waitFor(() => { expect(screen.queryByRole("dialog")).toBeNull(); });
    await userEvent.type(await openSearch("Search"), "k");
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("opens the filters with every list closed, and asks about answers only where there are some", async () => {
    stubFetch(serve([DECISION, SECOND]));
    open("/decisions", <DecisionsList tableId="decisions-all" showProject />);
    await screen.findByText("Keep the column name");
    await userEvent.click(screen.getByRole("button", { name: "Filter" }));
    await screen.findByRole("combobox", { name: "Project" });
    expect(screen.queryByRole("option")).toBeNull();
    expect(screen.queryByRole("combobox", { name: "Answered by" })).toBeNull();
    await userEvent.click(screen.getByRole("combobox", { name: "Project" }));
    expect((await screen.findAllByRole("option")).length).toBeGreaterThan(0);
  });

  it("lists a day's second shift before its tenth, in the filter and as groups", async () => {
    stubFetch(serve([{ ...DECISION, shift: "2026-12-24-shift-10" }, { ...SECOND, shift: "2026-12-24-shift-2" }]));
    open("/decisions?group=shift", <DecisionsList tableId="decisions-all" showProject />);
    await screen.findByText("Keep the column name");
    const [first, last] = [screen.getByText("Keep the scheduled check"), screen.getByText("Keep the column name")];
    expect(first.compareDocumentPosition(last) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    await userEvent.click(screen.getByRole("button", { name: "Filter" }));
    await userEvent.click(await screen.findByRole("combobox", { name: "Shift" }));
    expect((await screen.findAllByRole("option")).map((option) => option.textContent)).toEqual(["2026-12-24-shift-2", "2026-12-24-shift-10"]);
  });

  it("names the item a decision came up in by its title, on its card and in the filter, and never by a bare id", async () => {
    stubFetch(serve([{ ...DECISION, itemTitle: "2. Keep the `Item` column" }, { ...SECOND, item: "zz99" }]));
    open("/decisions", <DecisionsList tableId="decisions-all" showProject />);
    await screen.findByText("Keep the column name");
    const cardOf = (title: string) => screen.getAllByTestId("decision-card").find((card) => card.textContent.includes(title));
    expect(cardOf("Keep the column name")).toHaveTextContent("export-notes · 2. Keep the Item column");
    expect(cardOf("Keep the scheduled check")).not.toHaveTextContent("zz99");
    await userEvent.click(screen.getByRole("button", { name: "Filter" }));
    await userEvent.click(await screen.findByRole("combobox", { name: "Item" }));
    expect(await screen.findByRole("option", { name: "2. Keep the Item column" })).toBeInTheDocument();
  });

  it("marks an answer as the person's own only when they clicked it", async () => {
    const catalog = new ActionCatalog();
    open("/decisions", <DecisionsList tableId="decisions-p1" projectId="p1" showProject={false} />, catalog);
    await screen.findByText("Keep the column name");
    const args = { projectId: "p1", decisionId: "k7qm", answer: "approve" };
    expect(await catalog.execute({ key: ANSWER_ACTION, args, idempotencyKey: "an-agent" })).toMatchObject({ status: RECEIPT_STATUSES.awaitingApproval });
    expect(await catalog.decide("an-agent", true)).toMatchObject({ status: RECEIPT_STATUSES.executed });
    expect(await catalog.execute(clickCall(ANSWER_ACTION, args))).toMatchObject({ status: RECEIPT_STATUSES.executed });
    expect(clicked).toEqual([false, true]);
  });

  it("offers the list's own capabilities in the catalog", async () => {
    const catalog = new ActionCatalog();
    open("/decisions", <DecisionsList tableId="decisions-p1" projectId="p1" showProject={false} />, catalog);
    await screen.findByText("Keep the column name");
    await waitFor(() => { expect(catalog.list().map((entry) => entry.key)).toContain(tableActionKey("decisions-p1", "rows.read")); });
    expect(catalog.list().map((entry) => entry.key)).toEqual(expect.arrayContaining(["decision.answer", "decision.open", "decision.find"]));
    expect(catalog.describe(tableActionKey("decisions-p1", "rows.read"))?.jsonSchema).toBeDefined();
  });

  it("refuses to narrow the list to a shift no decision came up in, and names the ones there are", async () => {
    const catalog = new ActionCatalog();
    const router = open("/decisions", <DecisionsList tableId="decisions-p1" projectId="p1" showProject={false} />, catalog);
    await screen.findByText("Keep the column name");
    const find = (args: Record<string, unknown>) => catalog.execute(clickCall("decision.find", args));
    expect(await find({ shift: "export-note" })).toMatchObject({ status: RECEIPT_STATUSES.failed, detail: expect.stringContaining("export-notes, tidy-logs") as unknown });
    expect(await find({ priorities: "Hihg" })).toMatchObject({ status: RECEIPT_STATUSES.failed, detail: expect.stringContaining("Critical, High, Low") as unknown });
    expect(await find({ state: "all", shift: "Tidy-Logs" })).toMatchObject({ status: RECEIPT_STATUSES.executed });
    await waitFor(() => { expect(new URLSearchParams(router.state.location.search).get("shift")).toBe("tidy-logs"); });
  });

  it("tells an agent a decision as it stands once it was answered while the list was open", async () => {
    let listed = DECISION;
    stubFetch((request) => serve([listed])(request));
    const catalog = new ActionCatalog();
    open("/decisions?state=all", <><Reread /><DecisionsList tableId="decisions-p1" projectId="p1" showProject={false} /></>, catalog);
    await screen.findByText(DECISION.title);
    listed = { ...DECISION, status: "approved", state: DECISION_STATES.approved, answer: "keep it" };
    await userEvent.click(screen.getByRole("button", { name: "Read again" }));
    await waitFor(() => { expect(screen.getByTestId("decision-card")).toHaveTextContent("keep it"); });
    const receipt = await act(() => catalog.execute(clickCall("decision.open", { decisionId: DECISION.id })));
    expect(receipt).toMatchObject({ status: RECEIPT_STATUSES.executed, result: { state: DECISION_STATES.approved, answer: "keep it" } });
  });

  it("reads out a decision as its record stands once its text changed while the list was open", async () => {
    let listed = DECISION;
    stubFetch((request) => serve([listed])(request));
    const catalog = new ActionCatalog();
    open("/decisions?state=all", <><Reread /><DecisionsList tableId="decisions-p1" projectId="p1" showProject={false} /></>, catalog);
    await screen.findByText(DECISION.title);
    listed = { ...DECISION, title: "Which lamp stays on?", text: "The hall has two." };
    await userEvent.click(screen.getByRole("button", { name: "Read again" }));
    await screen.findByText(listed.title);
    const receipt = await act(() => catalog.execute(clickCall("decision.open", { decisionId: DECISION.id })));
    expect(receipt).toMatchObject({ status: RECEIPT_STATUSES.executed, result: { title: listed.title, text: listed.text } });
  });

  it("says that the filters leave nothing, and clears them with one press", async () => {
    open("/decisions?q=nothing-like-it", <DecisionsList tableId="decisions-p1" projectId="p1" showProject={false} />);
    expect(await screen.findByText("No decision matches what you chose.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Clear the filters" }));
    await waitFor(() => { expect(titles()).toHaveLength(4); });
  });

  it("names each active filter above the list, and lets go of one, of what stands under it, or of all of them", async () => {
    const router = open("/decisions?project=p1&shift=tidy&tags=bug", <DecisionsList tableId="decisions" showProject />);
    const line = await screen.findByRole("region", { name: "Active filters" });
    const named = () => [...line.querySelectorAll("[data-filter]")].map((filter) => filter.getAttribute("data-filter"));
    expect(within(line).getByText(/^State: .*Open/)).toBeInTheDocument();
    expect(named()).toEqual(["state", "project", "shift", "tags"]);
    within(line).getByRole("button", { name: "Clear Project" }).focus();
    await userEvent.keyboard("{Enter}");
    await waitFor(() => { expect(named()).toEqual(["state", "tags"]); });
    expect(Object.fromEntries(new URLSearchParams(router.state.location.search))).toEqual({ tags: "bug" });
    // The keyboard goes on in the line, at the first filter left.
    await waitFor(() => { expect(line).toHaveFocus(); });
    await userEvent.keyboard("{Tab}");
    expect(within(line).getByRole("button", { name: "Clear State" })).toHaveFocus();
    await userEvent.click(within(line).getByRole("button", { name: "Clear all" }));
    await waitFor(() => { expect(screen.queryByRole("region", { name: "Active filters" })).toBeNull(); });
    expect(Object.fromEntries(new URLSearchParams(router.state.location.search))).toEqual({ state: "all" });
  });

  it("clears the state it opens on too, so every decision shows, and keeps the order, the grouping and the layout", async () => {
    const router = open("/decisions?sort=title&order=asc&group=state&view=table", <DecisionsList tableId="decisions-p1" projectId="p1" showProject={false} />);
    await waitFor(() => { expect(screen.getAllByTestId("decision-group")).toHaveLength(1); });
    await userEvent.click(screen.getByRole("button", { name: "Filter" }));
    await userEvent.click(await screen.findByRole("button", { name: "Clear" }));
    await waitFor(() => { expect(screen.getAllByTestId("decision-group").map((group) => group.getAttribute("data-group"))).toEqual(["Approved", "Ignored", "Open"]); });
    expect(Object.fromEntries(new URLSearchParams(router.state.location.search))).toEqual({ state: "all", sort: "title", order: "asc", group: "state", view: "table" });
  });

  it("sorts every group from one group's header, turns the order round on another press, and shows it in the sort menu", async () => {
    const rows = [
      { ...DECISION, id: "lo1w", title: "Low one", priority: "low", shift: "alpha", state: "open" as const },
      { ...DECISION, id: "hi1h", title: "High one", priority: "high", shift: "alpha", state: "open" as const },
      { ...DECISION, id: "lo2w", title: "Low two", priority: "low", shift: "beta", state: "open" as const },
      { ...DECISION, id: "hi2h", title: "High two", priority: "high", shift: "beta", state: "open" as const },
    ];
    stubFetch(serve(rows));
    const router = open("/decisions?group=shift&view=table", <DecisionsList tableId="decisions-p1" projectId="p1" showProject={false} />);
    const listed = () => screen.getAllByTestId("decision-group").map((group) => within(group).getAllByRole("row").slice(1).map((row) => rows.find(({ title }) => row.textContent.includes(title))?.title));
    await waitFor(() => { expect(screen.getAllByRole("table")).toHaveLength(2); });
    const press = async () => {
      const [first] = screen.getAllByRole("table");
      if (first === undefined) throw new Error("the first group's table is missing");
      await userEvent.click(within(first).getByRole("button", { name: /Priority and tags/ }));
    };
    await press();
    await waitFor(() => { expect(listed()).toEqual([["High one", "Low one"], ["High two", "Low two"]]); });
    expect(screen.getAllByRole("columnheader", { name: /Priority and tags/ }).map((head) => head.getAttribute("aria-sort"))).toEqual(["ascending", "ascending"]);
    await press();
    await waitFor(() => { expect(listed()).toEqual([["Low one", "High one"], ["Low two", "High two"]]); });
    expect(Object.fromEntries(new URLSearchParams(router.state.location.search))).toMatchObject({ sort: "priority", order: "desc" });
    // A table on its own lets go of the order at a third press; the page always has one, so it turns round again.
    await press();
    await waitFor(() => { expect(listed()).toEqual([["High one", "Low one"], ["High two", "Low two"]]); });

    await userEvent.click(screen.getByRole("button", { name: "Sort" }));
    expect(await screen.findByRole("menuitem", { name: "Priority" })).toHaveAttribute("aria-current", "true");
    await userEvent.click(screen.getByRole("menuitem", { name: "Name" }));
    await waitFor(() => { expect(screen.getAllByRole("columnheader", { name: /^Name/ }).map((head) => head.getAttribute("aria-sort"))).toEqual(["ascending", "ascending"]); });
  });

  it.each(["cards", "table"])("closes a group from its heading, which keeps its count, and opens it again, in %s", async (view) => {
    const settled: Decision = { ...DECISION, id: "ap1v", title: "Already settled", state: "approved" };
    stubFetch(serve([DECISION, SECOND, settled]));
    open(`/decisions?state=all&group=state&view=${view}`, <DecisionsList tableId="decisions-p1" projectId="p1" showProject={false} />);
    const heading = await screen.findByRole("button", { name: /^Open\s*2$/ });
    expect(heading).toHaveAttribute("aria-expanded", "true");
    expect(await screen.findByText(DECISION.title)).toBeInTheDocument();
    heading.focus();
    await userEvent.keyboard("{Enter}");
    expect(heading).toHaveAttribute("aria-expanded", "false");
    expect(heading).toHaveTextContent("2");
    expect(screen.queryByText(DECISION.title)).toBeNull();
    expect(screen.getByText(settled.title)).toBeInTheDocument();
    await userEvent.click(heading);
    expect(await screen.findByText(DECISION.title)).toBeInTheDocument();
  });

  it("takes no words into an answer while it is on its way", async () => {
    stubFetch(serve([DECISION, SECOND]));
    open("/decisions", <DecisionsList tableId="decisions-p1" projectId="p1" showProject={false} />);
    await userEvent.click(await screen.findByText(DECISION.title));
    const dialog = await decisionDialog(DECISION.title);
    const note = within(dialog).getByLabelText("Note (optional)");
    await userEvent.type(note, "Keep it.");
    const release = holdRequests("POST");
    await userEvent.click(within(within(dialog).getByTestId("decision-answer")).getAllByRole("button").at(-1) ?? dialog);
    await userEvent.type(note, " For a week.");
    expect(note).toHaveValue("Keep it.");
    release();
  });

  it("opens another decision with a fresh answer form, and keeps the words typed for the first", async () => {
    stubFetch(serve([DECISION, SECOND]));
    open("/decisions", <DecisionsList tableId="decisions-p1" projectId="p1" showProject={false} />);
    await userEvent.click(await screen.findByText(DECISION.title));
    const firstDialog = await decisionDialog(DECISION.title);
    await userEvent.type(within(firstDialog).getByLabelText("Note (optional)"), "A note for the first decision.");
    await userEvent.keyboard("{Escape}");

    await userEvent.click(screen.getByText(SECOND.title));
    const secondDialog = await decisionDialog(SECOND.title);
    expect(within(secondDialog).getByLabelText("Note (optional)")).toHaveValue("");
    await userEvent.keyboard("{Escape}");

    // Its Reject button opens the first one on that answer, with the words still there.
    const card = screen.getAllByTestId("decision-card").find((candidate) => candidate.textContent.includes(DECISION.title));
    if (card === undefined) throw new Error("the first decision's card is missing");
    await userEvent.click(within(card).getByRole("button", { name: "Reject" }));
    expect(within(await decisionDialog(DECISION.title)).getByLabelText("Why (optional, the shift reads this)")).toHaveValue("A note for the first decision.");
  });

  it("reaches every card by Tab, past the buttons of the card before it, opens it with Enter and comes back to it on Escape", async () => {
    stubFetch(serve([DECISION, SECOND]));
    open("/decisions?order=asc&sort=title", <DecisionsList tableId="decisions-p1" projectId="p1" showProject={false} />);
    await waitFor(() => { expect(titles()).toHaveLength(2); });
    const second = screen.getAllByTestId("decision-card")[1];
    if (second === undefined) throw new Error("the second card is missing");
    const opener = within(second).getAllByRole("button")[0];
    if (opener === undefined) throw new Error("the second card has no button");
    for (let step = 0; step < 100 && document.activeElement !== opener; step += 1) await userEvent.tab();
    expect(opener).toHaveFocus();

    await userEvent.keyboard("{Enter}");
    await decisionDialog(opener.textContent);
    await userEvent.keyboard("{Escape}");
    await waitFor(() => { expect(screen.queryByRole("dialog")).toBeNull(); });
    await waitFor(() => { expect(opener).toHaveFocus(); });
  });

  it("leaves a newer dialog open when a previous decision finishes saving", async () => {
    let complete: (response: Response) => void = () => { throw new Error("the answer request is missing"); };
    const response = new Promise<Response>((resolve) => { complete = resolve; });
    const reads = serve([DECISION, SECOND]);
    let posts = 0;
    stubFetch((request) => {
      if (request.method !== "POST") return reads(request);
      posts += 1;
      return response;
    });
    open("/decisions", <DecisionsList tableId="decisions-p1" projectId="p1" showProject={false} />);
    await userEvent.click(await screen.findByText(DECISION.title));
    const firstDialog = await decisionDialog(DECISION.title);
    await userEvent.click(within(firstDialog).getByRole("button", { name: "Approve" }));
    await waitFor(() => { expect(posts).toBe(1); });
    await userEvent.keyboard("{Escape}");
    await userEvent.click(screen.getByText(SECOND.title));
    const secondDialog = await decisionDialog(SECOND.title);

    await act(async () => {
      complete(Response.json({ decision: { ...DECISION, status: "approved", state: DECISION_STATES.approved } }));
      await response;
    });
    expect(secondDialog).toBeInTheDocument();
  });
});

describe("the decisions page", () => {
  afterEach(() => vi.unstubAllGlobals());

  const KEEL: Decision = { ...DECISION, id: "k2aa", title: "Keep the current schedule" };
  const decisionsOf = (url: string): Response => answered(url.includes("/p1/") ? [DECISION] : [KEEL], url);

  it("can retry when the project list fails to load", async () => {
    let projectsAvailable = false;
    stubFetch(({ url }) => {
      if (url === "/api/projects") return projectsAvailable ? Response.json(PROJECTS) : failedRead();
      return answered(url.includes("/p1/") ? [DECISION] : [], url);
    });
    open("/decisions", <DecisionsPage />);

    const alert = await screen.findByRole("alert");
    projectsAvailable = true;
    await userEvent.click(within(alert).getByRole("button", { name: "Try again" }));
    expect(await screen.findByText(DECISION.title)).toBeInTheDocument();
  });

  it("shows decisions from projects that loaded while retrying a failed project", async () => {
    let keelAvailable = false;
    stubFetch(({ url }) => {
      if (url === "/api/projects") return Response.json(PROJECTS);
      if (url.includes("/p1/")) return decisionsOf(url);
      return keelAvailable ? decisionsOf(url) : failedRead();
    });
    open("/decisions", <DecisionsPage />);

    const alert = await screen.findByRole("alert");
    expect(await screen.findByText(DECISION.title)).toBeInTheDocument();
    keelAvailable = true;
    await userEvent.click(within(alert).getByRole("button", { name: "Try again" }));
    expect(await screen.findByText(KEEL.title)).toBeInTheDocument();
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });

  it("shows the project on each card, and narrows the list to one project", async () => {
    stubFetch(({ url }) => (url === "/api/projects" ? Response.json(PROJECTS) : decisionsOf(url)));
    open("/decisions?project=p2", <DecisionsPage />);
    await waitFor(() => { expect(titles()).toEqual([KEEL.title]); });
    expect(screen.getByTestId("decision-card")).toHaveTextContent("keel");
  });

  it("keeps the decisions of two projects of the same name in groups of their own", async () => {
    const projects = PROJECTS.projects.map((project) => ({ ...project, name: "harbor", path: `/${project.name}/harbor` }));
    stubFetch(({ url }) => (url === "/api/projects" ? Response.json({ ...PROJECTS, projects }) : decisionsOf(url)));
    open("/decisions?group=project", <DecisionsPage />);
    await waitFor(() => {
      expect(screen.getAllByTestId("decision-group").map((group) => within(group).getAllByTestId("decision-card").map((card) => within(card).queryAllByRole("button")[0]?.textContent))).toEqual([[DECISION.title], [KEEL.title]]);
    });
  });

  it("keeps shifts of the same name in two projects apart, each named with its project", async () => {
    stubFetch(({ url }) => (url === "/api/projects" ? Response.json(PROJECTS) : answered(url.includes("/p1/") ? [DECISION] : [{ ...KEEL, shift: DECISION.shift }], url)));
    open("/decisions?group=shift", <DecisionsPage />);
    await waitFor(() => {
      expect(screen.getAllByTestId("decision-group").map((group) => [group.getAttribute("data-group"), within(group).getAllByTestId("decision-card").length])).toEqual([[`${DECISION.shift} · harbor`, 1], [`${DECISION.shift} · keel`, 1]]);
    });
  });

  it("lets a decision create a follow-up in a plan from its own project after retrying the lookup", async () => {
    let plansAvailable = false;
    const planPaths: string[] = [];
    const answers: { url: string; body: unknown }[] = [];
    stubFetch(({ url, method, body }) => {
      if (method === "POST") {
        answers.push({ url, body });
        return Response.json({ decision: { ...KEEL, status: "follow-up", state: DECISION_STATES.followUp } });
      }
      if (url === "/api/projects") return Response.json(PROJECTS);
      if (url.endsWith("/plans")) {
        planPaths.push(url);
        return plansAvailable
          ? Response.json({ plans: [{ key: "keel-maintenance", path: null, name: "Keel maintenance", contract: "", gates: [], items: [], record: null }] })
          : failedRead();
      }
      return decisionsOf(url);
    });
    open("/decisions", <DecisionsPage />);
    await userEvent.click(await screen.findByText(KEEL.title));
    const dialog = await decisionDialog(KEEL.title);
    await userEvent.click(within(dialog).getByRole("button", { name: "Add a follow-up to a plan" }));
    const alert = await within(dialog).findByRole("alert");
    plansAvailable = true;
    await userEvent.click(within(alert).getByRole("button", { name: "Try again" }));
    await within(dialog).findByRole("combobox", { name: "Plan for the follow-up" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Add the follow-up" }));
    expect(await within(dialog).findByText("Pick a plan, or name a new one.")).toBeInTheDocument();
    expect(answers).toEqual([]);
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Plan for the follow-up" }));
    await userEvent.click(await screen.findByRole("option", { name: "Keel maintenance" }));
    expect(planPaths).toEqual(["/api/projects/p2/plans", "/api/projects/p2/plans"]);
    await userEvent.click(await within(dialog).findByRole("button", { name: "Add the follow-up" }));
    await waitFor(() => { expect(answers).toEqual([{ url: "/api/projects/p2/decisions/k2aa", body: expect.objectContaining({ answer: "follow-up", plan: "Keel maintenance" }) as unknown }]); });
  });

  it("dismisses the notices of every project with one press, and says why one of them stayed", async () => {
    const dismissed: string[] = [];
    stubFetch(({ url, method }) => {
      if (url === "/api/projects") return Response.json(PROJECTS);
      if (method === "POST" && url.includes("/p1/")) return Response.json({ error: ERROR_CODES.nsRefused, detail: "The lock is busy." }, { status: HTTP_STATUS.conflict });
      if (method === "POST") {
        dismissed.push(url);
        return Response.json({ decision: DISMISSED });
      }
      return answered([{ ...NOTICE, id: url.includes("/p1/") ? "n1aa" : "n2bb" }], url);
    });
    open("/decisions", <DecisionsPage />);
    const notices = await screen.findByTestId("decision-notices");
    await userEvent.click(within(notices).getByRole("button", { name: /Notices/ }));
    await userEvent.click(await within(notices).findByRole("button", { name: "Dismiss all" }));
    expect(await within(notices).findByRole("alert")).toHaveTextContent("The lock is busy.");
    expect(dismissed).toEqual(["/api/projects/p2/decisions/n2bb"]);
  });

  it("starts a new plan with a follow-up when the project has none", async () => {
    stubFetch((request) => (request.url.endsWith("/plans") ? Response.json({ plans: [] }) : serve([DECISION])(request)));
    sent = [];
    open("/decisions", <DecisionsList tableId="decisions-p1" projectId="p1" showProject={false} />);
    await userEvent.click(await screen.findByText(DECISION.title));
    const view = await screen.findByTestId("decision-view");
    await userEvent.click(within(view).getByRole("button", { name: "Add a follow-up to a plan" }));
    await userEvent.type(await within(view).findByRole("textbox", { name: "Plan for the follow-up" }), "Tidy names ");
    await userEvent.click(within(view).getByRole("button", { name: "Add the follow-up" }));
    await waitFor(() => { expect(sent).toEqual([{ url: "/api/projects/p1/decisions/k7qm", body: { answer: "follow-up", plan: "Tidy names" } }]); });
  });
});
