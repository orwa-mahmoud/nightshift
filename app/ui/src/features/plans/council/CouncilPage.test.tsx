import type { CouncilDetail, CouncilEntry } from "@contracts/council";
import type { Plan } from "@contracts/plans";
import { ActionCatalog } from "@shared/catalog/catalog";
import { clickCall } from "@shared/catalog/context";
import { useChatPanel } from "@shared/chat/panel";
import { cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { createMemoryRouter, RouterProvider } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { agentOf, overviewOf } from "../../../../test/agents";
import { holdRequests, stubFetch } from "../../../../test/fetch-stub";
import { renderWithProviders } from "../../../../test/render";
import { CouncilPage } from "./CouncilPage";
import { NOTHING_LACKS, NO_ROLES } from "../../../../test/plans";

const PLAN: Plan = { key: "alpha", name: "Alpha", path: null, updated: null, contract: "# Alpha\n", gates: [], roles: NO_ROLES, items: [], record: null, ...NOTHING_LACKS };
const AT = "2026-12-12T10:00:00Z";
const BASE: CouncilDetail = {
  council: { id: "c1", projectId: "p1", planKey: "alpha", title: "Which store", createdAt: AT, busy: false },
  settings: {
    context: "changes",
    independentFirst: true,
    turns: [],
    pace: "together",
    autonomy: "collaborative",
    ownerDecides: ["architecture"],
    editing: { mode: "one", editors: [] },
    verifying: { mode: "others", count: 1, verifiers: [] },
    warnAtTokens: null,
    budgetTokens: null,
  },
  participants: [
    { id: "p1", label: "Ana", seat: { host: "claude", connection: null, model: "opus", effort: null }, sessionId: "s-ana", groups: ["red"], context: null, state: "idle", edits: true, usedTokens: 1200, character: { character: null, from: null } },
    { id: "p2", label: "Bo", seat: { host: "claude", connection: null, model: "opus", effort: null }, sessionId: "s-bo", groups: [], context: null, state: "idle", edits: false, usedTokens: null, character: { character: null, from: null } },
  ],
  entries: [],
  planRevision: "aaa.bbb.ccc",
  capacity: { cpus: 8, running: { claude: 2 } },
};
const EVERY_KIND: readonly CouncilEntry[] = [
  { kind: "asked", question: 1, by: "owner", action: "challenge", to: ["p2"], text: "Which store?", at: AT },
  { kind: "answered", question: 1, participant: "p2", independent: true, changed: null, text: "SQLite.", at: AT },
  { kind: "answered", question: 1, participant: "p1", independent: false, changed: true, text: "Postgres after all.", at: AT },
  { kind: "edited", participant: "p1", from: "rev-1", to: "rev-2", at: AT },
  { kind: "edited", participant: "p2", from: "rev-1", to: null, at: AT },
  { kind: "verified", participant: "p2", revision: "rev-2", text: "Reads right.", at: AT },
  { kind: "decided", question: 1, by: "owner", text: "SQLite.", at: AT },
  { kind: "joined", participant: "p3", at: AT },
  { kind: "left", participant: "p3", at: AT },
  { kind: "usage", participant: "p1", tokens: 50_000, budget: true, at: AT },
];
const json = (body: unknown, status = 200) => new Response(JSON.stringify(body), { status, headers: { "content-type": "application/json" } });

let detail: CouncilDetail;
let sent: { url: string; method: string; body: unknown }[];
let refusal: Response | null;

/** Shows which conversation the chat panel was asked to open. */
const PanelProbe = () => {
  const panel = useChatPanel();
  const front = panel.chats.at(-1);
  return <p data-testid="panel">{panel.opened && front !== undefined ? `${front.purpose}:${front.sessionId ?? ""}:${front.projectId ?? ""}` : "closed"}</p>;
};

const start = () => {
  const catalog = new ActionCatalog();
  const router = createMemoryRouter(
    [{ path: "/projects/:projectId/plans/:planKey/councils/:councilId", element: <><CouncilPage /><PanelProbe /></> }],
    { initialEntries: ["/projects/p1/plans/alpha/councils/c1"] },
  );
  renderWithProviders(<RouterProvider router={router} />, { catalog });
  return { catalog };
};

const lastSent = () => sent[sent.length - 1];

const pick = async (name: string | RegExp, option: string) => {
  await userEvent.click(screen.getByRole("combobox", { name }));
  await userEvent.click(await screen.findByRole("option", { name: option }));
};

/** Opens how the council works, which waits behind its own button. */
const openSettings = async () => {
  await userEvent.click(await screen.findByRole("button", { name: "Change: How the council works" }));
};

describe("a planning council", () => {
  beforeEach(() => {
    detail = BASE;
    sent = [];
    refusal = null;
    stubFetch(({ url, method, body }) => {
      if (method !== "GET") {
        sent.push({ url, method, body });
        if (refusal !== null) return refusal;
        if (url.endsWith("/messages")) return json({ question: 2 }, 202);
        if (url.endsWith("/participants")) return json({ participant: "p3" }, 201);
        return new Response(null, { status: 204 });
      }
      if (url === "/api/councils/c1") return json(detail);
      if (url.startsWith("/api/councils")) return json({ councils: [detail.council] });
      if (url === "/api/projects") return json({ listPath: "/list", projects: [{ id: "p1", name: "harbor", path: "/work/harbor", state: "ready" }] });
      if (url === "/api/agents") return json(overviewOf(["claude", "codex"]));
      if (url === "/api/agents/claude") return json(agentOf("claude", ["opus"]));
      if (url === "/api/agents/codex") return json(agentOf("codex", ["gpt-5"]));
      if (url === "/api/settings") return json({ settings: { models: { connections: {}, roles: {}, projects: {} } }, hasOwnBackground: false });
      return json({ plan: PLAN });
    });
  });

  afterEach(() => {
    vi.unstubAllGlobals();
    sessionStorage.clear();
  });

  it("shows every kind of entry, a stale edit and a budget stop as such, and each participant's usage", async () => {
    detail = { ...BASE, entries: EVERY_KIND };
    start();
    const entries = await screen.findAllByTestId("council-entry");
    expect(entries.map((entry) => entry.dataset.kind)).toEqual(["asked", "answered", "answered", "edited", "edited", "verified", "decided", "joined", "left", "usage"]);
    expect(entries[0]).toHaveTextContent("Question 1: You asked Bo");
    expect(entries[0]).toHaveTextContent("Find problems");
    expect(entries[1]).toHaveTextContent("Bo: first answer");
    expect(entries[2]).toHaveTextContent("Ana: reply to the others");
    expect(entries[2]).toHaveTextContent("Changed its answer");
    expect(entries[3]).toHaveTextContent("Ana changed the plan");
    expect(entries[4]).toHaveAttribute("data-flag", "stale");
    expect(entries[4]).toHaveTextContent("Bo's change was not saved: the plan had changed in the meantime");
    expect(entries[5]).toHaveTextContent("Bo checked the changed plan");
    expect(entries[6]).toHaveTextContent("You decided question 1");
    expect(entries[9]).toHaveAttribute("data-flag", "budget");
    expect(entries[9]).toHaveTextContent("Ana reached its limit at 50,000 tokens and answers no more");
    const [ana, bo] = screen.getAllByTestId("council-usage");
    expect(ana).toHaveTextContent("1,200 tokens used");
    expect(bo).toHaveTextContent("No usage reported yet");
    await openSettings();
    expect(screen.getByTestId("council-capacity")).toHaveTextContent("This computer has 8 processors. Running now: claude 2.");
  });

  it("leads on to the plan from a link to a council that is gone", async () => {
    stubFetch(() => json({ error: "not-found" }, 404));
    start();
    const gone = within(await screen.findByTestId("council-gone"));
    expect(gone.getAllByRole("link").map((link) => link.getAttribute("href"))).toEqual(expect.arrayContaining(["/projects/p1/plans/alpha", "/projects/p1?tab=plans"]));
  });

  it("warns about usage only when a warning entry arrives", async () => {
    detail = { ...BASE, entries: EVERY_KIND.slice(0, 3) };
    start();
    await screen.findAllByTestId("council-entry");
    expect(screen.queryByText(/past your warning/)).not.toBeInTheDocument();
    await openSettings();
    detail = { ...BASE, entries: [...EVERY_KIND.slice(0, 3), { kind: "usage", participant: "p2", tokens: 9000, budget: false, at: AT }] };
    // A change the live stream reports reads the council again; a click does the same.
    await userEvent.click(screen.getByRole("checkbox", { name: /First answers are given alone/ }));
    expect(await screen.findByText("Bo has used 9,000 tokens, past your warning")).toBeInTheDocument();
    expect(screen.getAllByTestId("council-entry").at(-1)).toHaveAttribute("data-flag", "warning");
  });

  it("leaves `to` out for @names in the text, and sends the picked recipients as `to`", async () => {
    start();
    const composer = await screen.findByTestId("council-composer");
    const message = within(composer).getByRole("textbox", { name: /Your message/ });
    await userEvent.type(message, "@Ana which store?");
    await userEvent.click(within(composer).getByRole("button", { name: "Send" }));
    await waitFor(() => { expect(lastSent()).toEqual({ url: "/api/councils/c1/messages", method: "POST", body: { text: "@Ana which store?", action: "ask" } }); });

    await userEvent.type(message, "Look again.");
    await pick("To", "Bo");
    await pick("To", "red");
    await userEvent.click(within(composer).getByRole("radio", { name: "Find problems" }));
    await userEvent.click(within(composer).getByRole("button", { name: "Send" }));
    await waitFor(() => { expect(lastSent()).toEqual({ url: "/api/councils/c1/messages", method: "POST", body: { text: "Look again.", action: "challenge", to: ["p2", "red"] } }); });
  });

  it("keeps what is typed while a message is still on its way", async () => {
    start();
    const composer = await screen.findByTestId("council-composer");
    const message = within(composer).getByRole("textbox", { name: /Your message/ });
    const release = holdRequests("POST");
    await userEvent.type(message, "Which store?");
    await userEvent.click(within(composer).getByRole("button", { name: "Send" }));
    await userEvent.type(message, " And why?");
    release();
    await waitFor(() => { expect(message).toHaveValue("And why?"); });
  });

  it("sends the message with what was picked for it, and answers are asked for again after each", async () => {
    start();
    const composer = await screen.findByTestId("council-composer");
    const message = within(composer).getByRole("textbox", { name: /Your message/ });
    const wanted = { challenge: "Find problems", verify: "Check the facts", compare: "Compare the answers", apply: "Change the plan" } as const;
    for (const [action, name] of Object.entries(wanted)) {
      await userEvent.type(message, `Do ${action}.`);
      await userEvent.click(within(composer).getByRole("radio", { name }));
      await userEvent.click(within(composer).getByRole("button", { name: "Send" }));
      await waitFor(() => { expect(lastSent()?.body).toEqual({ text: `Do ${action}.`, action }); });
    }
    expect(sent).toHaveLength(Object.keys(wanted).length);
    await waitFor(() => { expect(within(composer).getByRole("radio", { name: "Answer" })).toBeChecked(); });
  });

  it("says a round is going on, and the council's own reason for a refusal", async () => {
    start();
    const composer = await screen.findByTestId("council-composer");
    const message = within(composer).getByRole("textbox", { name: /Your message/ });
    refusal = json({ error: "invalid-request", detail: "@Nobody is nobody in this council" }, 400);
    await userEvent.type(message, "@Nobody look");
    await userEvent.click(within(composer).getByRole("button", { name: "Send" }));
    expect(await within(composer).findByText("The council refused that: @Nobody is nobody in this council")).toBeInTheDocument();
    refusal = json({ error: "invalid-request", detail: "a round is going on" }, 409);
    await userEvent.click(within(composer).getByRole("button", { name: "Send" }));
    expect(await within(composer).findByText("They are still answering. Wait until they are done, or stop them.")).toBeInTheDocument();
  });

  it("stops a round that is going on", async () => {
    detail = { ...BASE, council: { ...BASE.council, busy: true } };
    start();
    await userEvent.click(await screen.findByRole("button", { name: "Stop them" }));
    await waitFor(() => { expect(lastSent()).toEqual({ url: "/api/councils/c1/stop", method: "POST", body: undefined }); });
  });

  it("seats a participant mid-discussion, takes one out, and changes one's context", async () => {
    detail = { ...BASE, entries: EVERY_KIND.slice(0, 3) };
    start();
    await userEvent.click(await screen.findByRole("button", { name: "Add a participant" }));
    const join = await screen.findByTestId("council-join");
    await waitFor(async () => { await pick("Agent and model of the new participant", "codex · gpt-5"); });
    await userEvent.type(within(join).getByRole("textbox", { name: "Name of the new participant" }), "Cy");
    await userEvent.click(within(join).getByRole("button", { name: "Add to the council" }));
    await waitFor(() => { expect(lastSent()).toEqual({ url: "/api/councils/c1/participants", method: "POST", body: { host: "codex", model: "gpt-5", label: "Cy" } }); });

    const before = sent.length;
    await userEvent.click(screen.getByRole("button", { name: "Remove Bo from the council" }));
    const asked = await screen.findByRole("dialog", { name: "Remove Bo from the council?" });
    expect(sent).toHaveLength(before);
    await userEvent.click(within(asked).getByRole("button", { name: "Remove" }));
    await waitFor(() => { expect(lastSent()).toEqual({ url: "/api/councils/c1/participants/p2", method: "DELETE", body: undefined }); });

    // What a participant is told waits behind its own button, so the discussion stays near.
    expect(screen.queryByRole("combobox", { name: "What Ana reads from the others" })).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Change: Ana" }));
    await pick("What Ana reads from the others", "Every answer, word for word");
    await waitFor(() => { expect(lastSent()).toEqual({ url: "/api/councils/c1/participants/p1", method: "PATCH", body: { context: "transcript" } }); });
  });

  it("shows who gave no answer and why, and opens the conversation where it happened", async () => {
    detail = { ...BASE, entries: [...EVERY_KIND.slice(0, 1), { kind: "unanswered", participant: "p2", why: "The agent is signed out.", at: AT }] };
    start();
    const entry = (await screen.findAllByTestId("council-entry"))[1];
    if (entry === undefined) throw new Error("no missing answer shown");
    expect(entry).toHaveTextContent("Bo gave no answer");
    expect(entry).toHaveTextContent("The agent is signed out.");
    await userEvent.click(within(entry).getByRole("button", { name: "Open its chat" }));
    expect(screen.getByTestId("panel")).toHaveTextContent("plan:s-bo:p1");
  });

  it("keeps a message that is not sent yet when the page is left and opened again", async () => {
    start();
    const composer = await screen.findByTestId("council-composer");
    await userEvent.type(within(composer).getByRole("textbox", { name: /Your message/ }), "Look at the costs.");
    cleanup();
    start();
    expect(within(await screen.findByTestId("council-composer")).getByRole("textbox", { name: /Your message/ })).toHaveValue("Look at the costs.");
  });

  it("takes no group a name was typed for and left, and makes one only by its own line", async () => {
    start();
    await userEvent.click(await screen.findByRole("button", { name: "Change: Bo" }));
    const groups = screen.getByRole("combobox", { name: "Groups of Bo" });
    await userEvent.type(groups, "blue");
    await userEvent.tab();
    expect(await screen.findByText(/"blue" was not added/)).toBeInTheDocument();
    expect(sent).toEqual([]);
    await userEvent.type(groups, "blue");
    await userEvent.click(await screen.findByRole("option", { name: "New group: blue" }));
    await waitFor(() => { expect(lastSent()).toEqual({ url: "/api/councils/c1/participants/p2", method: "PATCH", body: { groups: ["blue"] } }); });
  });

  it("asks one participant to read an edit back as soon as others are chosen for it", async () => {
    detail = { ...BASE, settings: { ...BASE.settings, verifying: { mode: "off", count: 0, verifiers: [] } } };
    start();
    await openSettings();
    await pick("Who checks a change to the plan", "Other participants");
    await waitFor(() => { expect(lastSent()).toEqual({ url: "/api/councils/c1", method: "PATCH", body: { verifying: { mode: "others", count: 1, verifiers: [] } } }); });
  });

  it("says that the plan no longer waits, and offers no decision to put on its record", async () => {
    detail = { ...BASE, planRevision: null, entries: EVERY_KIND.slice(0, 1) };
    start();
    expect(await screen.findByTestId("council-plan-gone")).toHaveTextContent("Which store");
    expect(screen.queryByRole("button", { name: "Write my decision" })).not.toBeInTheDocument();
  });

  it("opens a participant's own plan conversation", async () => {
    start();
    const [ana] = await screen.findAllByTestId("council-participant");
    if (ana === undefined) throw new Error("no participant shown");
    await userEvent.click(within(ana).getByRole("button", { name: "Open its chat" }));
    expect(screen.getByTestId("panel")).toHaveTextContent("plan:s-ana:p1");
  });

  it("sends exactly the setting changed, each on its own", async () => {
    start();
    await openSettings();
    const patched = async (body: unknown) => {
      await waitFor(() => { expect(lastSent()).toEqual({ url: "/api/councils/c1", method: "PATCH", body }); });
    };
    await pick("What each one reads from the others", "Every answer, word for word");
    await patched({ context: "transcript" });
    await pick("How long they discuss", "They answer, then wait for you");
    await patched({ autonomy: "manual" });
    await pick("How many answer at a time", "One group at a time");
    await patched({ pace: "groups" });
    await userEvent.click(screen.getByRole("checkbox", { name: /First answers are given alone/ }));
    await patched({ independentFirst: false });
    await userEvent.type(screen.getByRole("combobox", { name: /Decisions only you make/ }), "the database{Enter}");
    await patched({ ownerDecides: ["architecture", "the database"] });
    await pick("Who changes the plan", "Every participant");
    await patched({ editing: { mode: "all", editors: [] } });
    const before = sent.length;
    await pick("Who checks a change to the plan", "The ones I pick");
    expect(sent).toHaveLength(before);
    await pick("Who checks it", "Bo");
    await patched({ verifying: { mode: "named", count: 0, verifiers: ["p2"] } });
    await userEvent.type(screen.getByRole("textbox", { name: /Warn me at/ }), "9000");
    await userEvent.tab();
    await patched({ warnAtTokens: 9000 });
    await userEvent.click(screen.getByRole("button", { name: "Move Bo earlier" }));
    await patched({ turns: ["p2", "p1"] });
  });

  it("keeps every topic and group named one right after the other while the council is slow to answer", async () => {
    start();
    await openSettings();
    const answer = holdRequests("PATCH");
    await userEvent.type(screen.getByRole("combobox", { name: /Decisions only you make/ }), "the database{Enter}the price{Enter}");
    await userEvent.click(screen.getByRole("button", { name: "Change: Bo" }));
    const groups = screen.getByRole("combobox", { name: "Groups of Bo" });
    for (const name of ["blue", "green"]) {
      await userEvent.type(groups, name);
      await userEvent.click(await screen.findByRole("option", { name: `New group: ${name}` }));
    }
    answer();
    await waitFor(() => { expect(sent).toHaveLength(4); });
    const of = (url: string) => sent.filter((request) => request.url === url).map((request) => request.body);
    expect(of("/api/councils/c1")).toEqual([{ ownerDecides: ["architecture", "the database"] }, { ownerDecides: ["architecture", "the database", "the price"] }]);
    expect(of("/api/councils/c1/participants/p2")).toEqual([{ groups: ["blue"] }, { groups: ["blue", "green"] }]);
  });

  it("records the owner's decision on the question it answers", async () => {
    detail = { ...BASE, entries: EVERY_KIND.slice(0, 3) };
    start();
    const [asked] = await screen.findAllByTestId("council-round");
    if (asked === undefined) throw new Error("no question shown");
    await userEvent.click(within(asked).getByRole("button", { name: "Write my decision" }));
    await userEvent.type(within(asked).getByRole("textbox", { name: /Your decision on question 1/ }), "SQLite.");
    await userEvent.click(within(asked).getByRole("button", { name: "Save my decision" }));
    await waitFor(() => { expect(lastSent()).toEqual({ url: "/api/councils/c1/decisions", method: "POST", body: { question: 1, text: "SQLite." } }); });
  });

  it("lets the assistant message, seat, change, decide and stop through the catalog", async () => {
    detail = { ...BASE, council: { ...BASE.council, busy: true }, entries: EVERY_KIND.slice(0, 3) };
    const { catalog } = start();
    await screen.findByTestId("council-composer");
    const run = async (key: string, args: Record<string, unknown>) => {
      const receipt = await catalog.execute(clickCall(key, args));
      expect(receipt.status, `${key}: ${receipt.detail ?? ""}`).toBe("executed");
      return lastSent();
    };
    expect(await run("council.message", { text: "Compare.", action: "compare", to: ["red"] })).toEqual({ url: "/api/councils/c1/messages", method: "POST", body: { text: "Compare.", action: "compare", to: ["red"] } });
    expect(await run("council.join", { host: "codex", groups: ["red"] })).toEqual({ url: "/api/councils/c1/participants", method: "POST", body: { host: "codex", groups: ["red"] } });
    expect(await run("council.participant", { participant: "p2", context: null })).toEqual({ url: "/api/councils/c1/participants/p2", method: "PATCH", body: { context: null } });
    expect(await run("council.settings", { budgetTokens: 20_000 })).toEqual({ url: "/api/councils/c1", method: "PATCH", body: { budgetTokens: 20_000 } });
    expect(await run("council.decide", { question: 1, text: "SQLite." })).toEqual({ url: "/api/councils/c1/decisions", method: "POST", body: { question: 1, text: "SQLite." } });
    expect(await run("council.leave", { participant: "p2" })).toEqual({ url: "/api/councils/c1/participants/p2", method: "DELETE", body: undefined });
    expect(await run("council.stop", {})).toEqual({ url: "/api/councils/c1/stop", method: "POST", body: undefined });
  });

  it("does not save a participant's name half written, on the Enter that ends a word being composed", async () => {
    detail = BASE;
    start();
    const [row] = await screen.findAllByTestId("council-participant");
    if (row === undefined) throw new Error("no participant shown");
    await userEvent.click(within(row).getByRole("button", { name: /^Change/ }));
    const field = within(row).getByRole("textbox", { name: /^Name of/ });
    const before = sent.length;
    fireEvent.change(field, { target: { value: "にほん" } });
    fireEvent.keyDown(field, { key: "Enter", isComposing: true });
    expect(sent).toHaveLength(before);
    fireEvent.change(field, { target: { value: "日本" } });
    fireEvent.keyDown(field, { key: "Enter" });
    await waitFor(() => { expect(lastSent()).toMatchObject({ method: "PATCH", body: { label: "日本" } }); });
  });
});
