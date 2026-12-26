import type { Delegation } from "@contracts/delegation";
import { DELEGATION_PATHS, PERSON_CLICK_HEADER, REQUESTER } from "@contracts/delegation";
import { ACTION_KINDS } from "@contracts/catalog";
import { MINUTE_MS } from "@core/time";
import { ActionCatalog } from "@shared/catalog/catalog";
import { REPRESENTATIVE_KEYS } from "@shared/delegation/guidance";
import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { overviewOf } from "../../../test/agents";
import { characterOf, charactersOf } from "../../../test/characters";
import { holdRequests, type StubRequest, stubFetch } from "../../../test/fetch-stub";
import { halfType } from "../../../test/half-type";
import { renderWithProviders } from "../../../test/render";
import { DelegationsPage } from "./DelegationsPage";

const json = (body: unknown, status = 200) => new Response(JSON.stringify(body), { status, headers: { "content-type": "application/json" } });

const delegationOf = (id: string, overrides: Partial<Delegation> = {}): Delegation => ({
  id,
  representative: "ana",
  projects: [],
  actions: [],
  sessions: [],
  conversation: null,
  decisions: false,
  irreversible: false,
  level: "approve",
  until: null,
  createdAt: "2026-12-13T09:00:00Z",
  revokedAt: null,
  ...overrides,
});

/** Two conversations with one title, each in a project of its own. */
const SESSIONS = [{ id: "s1", projectId: "p1" }, { id: "s2", projectId: "p2" }].map((session) => ({ ...session, title: "Tidy up", host: "claude", connection: null, model: null, effort: null, purpose: "project", shiftId: null, state: "idle", createdAt: "2026-12-13T09:00:00Z", character: { character: null, from: null }, askBefore: "writes", planMode: false, skills: [] }));

let delegations: Delegation[];
let sent: StubRequest[];
/** The server fails every change. */
let isRefusing: boolean;

const open = (catalog = new ActionCatalog()) => {
  renderWithProviders(
    <MemoryRouter>
      <DelegationsPage />
    </MemoryRouter>,
    { catalog },
  );
  return catalog;
};

describe("the delegations page", () => {
  beforeEach(() => {
    delegations = [delegationOf("d1")];
    sent = [];
    isRefusing = false;
    stubFetch((request) => {
      const { url, method } = request;
      if (method !== "GET") {
        sent.push(request);
        if (isRefusing) return json({ error: "internal" }, 500);
        if (method === "DELETE") delegations = delegations.map((delegation) => (DELEGATION_PATHS.delegation(delegation.id) === url ? { ...delegation, revokedAt: "2026-12-13T10:00:00Z" } : delegation));
        if (method === "POST") delegations = [...delegations, delegationOf("d2", { representative: null, level: "draft" })];
        return json({});
      }
      if (url === DELEGATION_PATHS.delegations) return json({ delegations });
      if (url === "/api/agents") return json(overviewOf(["claude"], { titles: { claude: "Claude Code" } }));
      if (url === "/api/characters") return json(charactersOf([characterOf("ana", "Ana"), characterOf("old", "Old Bo", { retired: true })]));
      if (url === "/api/projects") return json({ listPath: "/list", projects: [{ id: "p1", name: "harbor", path: "/work/harbor", state: "ready" }, { id: "p2", name: "keel", path: "/work/keel", state: "ready" }] });
      if (url === "/api/chat/sessions") return json({ hosts: ["claude"], sessions: SESSIONS });
      return json({ settings: {}, hasOwnBackground: false });
    });
  });

  afterEach(() => {
    vi.useRealTimers();
    vi.unstubAllGlobals();
  });

  it("grants and revokes only from the person's click, each carrying the person's header", async () => {
    open();
    await userEvent.click(await screen.findByRole("button", { name: "Let an agent act for you" }));
    const form = await screen.findByTestId("delegation-form");
    await userEvent.click(within(form).getByRole("radio", { name: /Prepares changes/ }));
    await userEvent.click(within(form).getByRole("button", { name: "Allow" }));
    await waitFor(() => { expect(sent).toHaveLength(1); });
    expect(sent[0]).toMatchObject({ url: DELEGATION_PATHS.delegations, method: "POST", body: { representative: null, level: "draft", projects: [], actions: [], sessions: [], decisions: false, irreversible: false, until: null } });
    expect(sent[0]?.headers.get(PERSON_CLICK_HEADER)).toBe("1");

    await userEvent.click(await screen.findByRole("button", { name: "Revoke the delegation for Ana" }));
    expect(sent).toHaveLength(1);
    await userEvent.click(within(await screen.findByRole("dialog", { name: /Revoke/ })).getByRole("button", { name: "Revoke" }));
    await waitFor(() => { expect(sent).toHaveLength(2); });
    expect(sent[1]).toMatchObject({ url: DELEGATION_PATHS.delegation("d1"), method: "DELETE" });
    expect(sent[1]?.headers.get(PERSON_CLICK_HEADER)).toBe("1");
    // Kept for the record, revoked, with nothing left to change.
    const card = await waitFor(() => {
      const found = screen.getAllByTestId("delegation").find((node) => node.getAttribute("data-delegation") === "d1");
      expect(found).toHaveAttribute("data-standing", "revoked");
      return found;
    });
    expect(card).toHaveTextContent(/Revoked/);
    expect(within(card ?? document.body).queryByRole("button", { name: /Revoke/ })).toBeNull();
  });

  it("lets the changes picked say whether decisions are answered, and a card names no answer it may not give", async () => {
    delegations = [delegationOf("d1", { actions: ["draft.save", "decision.answer"] })];
    const catalog = new ActionCatalog();
    for (const key of ["draft.save", "decision.answer"]) catalog.register({ descriptor: { key, kind: ACTION_KINDS.write, description: key, arguments: { type: "object", properties: {}, required: [], additionalProperties: false } }, run: () => null });
    open(catalog);
    const card = await screen.findByTestId("delegation");
    expect(card).toHaveTextContent("Changes: Write or change a draft");
    expect(card).not.toHaveTextContent(/decision/i);

    await userEvent.click(screen.getByRole("button", { name: "Let an agent act for you" }));
    const form = await screen.findByTestId("delegation-form");
    await userEvent.click(within(form).getByRole("radio", { name: /Acts without asking/ }));
    expect(within(form).getByRole("switch", { name: /^May answer decisions for you/ })).not.toBeChecked();
    await userEvent.click(within(form).getByRole("combobox", { name: "Changes" }));
    await userEvent.click(await screen.findByRole("option", { name: "Answer a decision" }));
    expect(within(form).queryByRole("switch", { name: /^May answer decisions for you/ })).toBeNull();
    await userEvent.click(within(form).getByRole("button", { name: "Allow" }));
    await waitFor(() => { expect(sent).toHaveLength(1); });
    expect(sent[0]).toMatchObject({ body: { actions: ["decision.answer"], decisions: true } });
  });

  it("covers what cannot be undone only where the person turns it on, and only while it acts without asking", async () => {
    delegations = [delegationOf("d1", { level: "execute", irreversible: true })];
    open();
    expect(await screen.findByTestId("delegation")).toHaveTextContent("Acts without asking, also what cannot be undone");
    await userEvent.click(screen.getByRole("button", { name: "Let an agent act for you" }));
    const form = within(await screen.findByTestId("delegation-form"));
    const irreversible = { name: /^Also what cannot be undone/ };
    await userEvent.click(form.getByRole("radio", { name: /Asks you each time/ }));
    expect(form.queryByRole("switch", irreversible)).toBeNull();
    await userEvent.click(form.getByRole("radio", { name: /Acts without asking/ }));
    expect(form.getByRole("switch", irreversible)).not.toBeChecked();
    await userEvent.click(form.getByRole("switch", irreversible));
    await userEvent.click(form.getByRole("button", { name: "Allow" }));
    await waitFor(() => { expect(sent).toHaveLength(1); });
    expect(sent[0]).toMatchObject({ body: { level: "execute", irreversible: true } });
  });

  it("offers every change from this page, drops what no longer fits, and sends none for a level that changes nothing", async () => {
    open();
    await userEvent.click(await screen.findByRole("button", { name: "Let an agent act for you" }));
    const form = within(await screen.findByTestId("delegation-form"));
    // A level that only shows the way has no change and no conversation to pick.
    expect(form.queryByRole("combobox", { name: "Changes" })).toBeNull();
    await userEvent.click(form.getByRole("radio", { name: /Acts without asking/ }));
    // No screen that starts a shift is open, and the change can be picked all the same.
    await userEvent.click(form.getByRole("combobox", { name: "Changes" }));
    await userEvent.click(await screen.findByRole("option", { name: "Start a shift" }));
    await userEvent.click(form.getByRole("combobox", { name: "Conversations it may write in" }));
    await userEvent.click(await screen.findByRole("option", { name: "Tidy up · harbor" }));
    // Another project's conversations go once the delegation is for this one alone.
    await userEvent.click(form.getByRole("combobox", { name: "Projects" }));
    await userEvent.click(await screen.findByRole("option", { name: "keel" }));
    await userEvent.click(form.getByRole("combobox", { name: "Conversations it may write in" }));
    expect((await screen.findAllByRole("option", { name: /Tidy up/ })).map((option) => option.textContent)).toEqual(["Tidy up · keel"]);
    await userEvent.click(form.getByRole("radio", { name: /Only shows you the way/ }));
    await userEvent.click(form.getByRole("button", { name: "Allow" }));
    await waitFor(() => { expect(sent).toHaveLength(1); });
    expect(sent[0]).toMatchObject({ body: { level: "read", projects: ["p2"], actions: [], sessions: [], decisions: false } });
  });

  it("marks a retired character and a project that is gone, keeps them on a save, and takes no end already past", async () => {
    delegations = [delegationOf("d1", { representative: "old", projects: ["p9"], level: "execute" })];
    open();
    expect(await screen.findByText("Projects: A project no longer on your list")).toBeInTheDocument();
    await userEvent.click(await screen.findByRole("button", { name: "Change the delegation for Old Bo (retired)" }));
    const form = within(await screen.findByTestId("delegation-form"));
    expect(form.getByRole("combobox", { name: "Who may act for you" })).toHaveValue("Old Bo (retired)");
    const until = form.getByLabelText("Until");
    fireEvent.change(until, { target: { value: "2020-01-01T10:00" } });
    await userEvent.click(form.getByRole("button", { name: "Save" }));
    expect(await form.findByText(/That time has passed/)).toBeInTheDocument();
    expect(sent).toEqual([]);
    fireEvent.change(until, { target: { value: "" } });
    await userEvent.click(form.getByRole("radio", { name: /Asks you each time/ }));
    await userEvent.click(form.getByRole("button", { name: "Save" }));
    await waitFor(() => { expect(sent).toHaveLength(1); });
    expect(sent[0]).toMatchObject({ method: "PATCH", body: { level: "approve" } });
  });

  it("never takes an end that is only half typed for no end at all", async () => {
    open();
    await userEvent.click(await screen.findByRole("button", { name: "Let an agent act for you" }));
    const form = within(await screen.findByTestId("delegation-form"));
    halfType(form.getByLabelText("Until"));
    await userEvent.click(form.getByRole("button", { name: "Allow" }));
    expect(await form.findByText(/The date and time are not complete/)).toBeInTheDocument();
    expect(sent).toEqual([]);
  });

  it("opens a form without what went wrong in the one closed before it", async () => {
    open();
    isRefusing = true;
    await userEvent.click(await screen.findByRole("button", { name: "Change the delegation for Ana" }));
    await userEvent.click(within(await screen.findByTestId("delegation-form")).getByRole("radio", { name: /Acts without asking/ }));
    await userEvent.click(screen.getByRole("button", { name: "Save" }));
    expect(await screen.findByRole("alert")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Cancel" }));
    await userEvent.click(within(await screen.findByRole("dialog", { name: "Close without saving?" })).getByRole("button", { name: "Close without saving" }));
    await waitFor(() => { expect(screen.queryByRole("dialog")).toBeNull(); });
    await userEvent.click(screen.getByRole("button", { name: "Let an agent act for you" }));
    await screen.findByTestId("delegation-form");
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("keeps the form open now when the one closed before it is saved late", async () => {
    const saving = vi.spyOn(open(), "execute");
    const answer = holdRequests("PATCH");
    await userEvent.click(await screen.findByRole("button", { name: "Change the delegation for Ana" }));
    await userEvent.click(within(await screen.findByTestId("delegation-form")).getByRole("radio", { name: /Acts without asking/ }));
    await userEvent.click(screen.getByRole("button", { name: "Save" }));
    await userEvent.keyboard("{Escape}");
    await userEvent.click(within(await screen.findByRole("dialog", { name: "Close without saving?" })).getByRole("button", { name: "Close without saving" }));
    await waitFor(() => { expect(screen.queryByRole("dialog")).toBeNull(); });
    await userEvent.click(screen.getByRole("button", { name: "Let an agent act for you" }));
    await screen.findByTestId("delegation-form");
    answer();
    await act(async () => { await saving.mock.results[0]?.value; });
    expect(screen.getByTestId("delegation-form")).toBeInTheDocument();
  });

  it("shows a delegation as ended once its time passes on a page left open", async () => {
    vi.useFakeTimers({ toFake: ["Date", "setInterval", "clearInterval"] });
    delegations = [delegationOf("d1", { until: new Date(Date.now() + MINUTE_MS / 2).toISOString() })];
    open();
    expect(await screen.findByTestId("delegation")).toHaveAttribute("data-standing", "active");
    act(() => { vi.advanceTimersByTime(MINUTE_MS); });
    expect(screen.getByTestId("delegation")).toHaveAttribute("data-standing", "ended");
    expect(screen.queryByRole("button", { name: "Change the delegation for Ana" })).toBeNull();
  });

  it("asks before it stops a shift an agent started, and says when that did not work", async () => {
    const catalog = new ActionCatalog();
    const anything = { type: "object", properties: { projectId: { type: "string", description: "The project." }, shiftId: { type: "string", description: "The shift." }, reason: { type: "string", description: "Why." } }, required: [], additionalProperties: false } as const;
    const stopped = vi.fn(() => { throw new Error("no answer"); });
    catalog.register({ descriptor: { key: REPRESENTATIVE_KEYS.startShift, kind: ACTION_KINDS.read, description: "Start.", arguments: anything }, run: () => ({ shiftId: "night" }) });
    catalog.register({ descriptor: { key: REPRESENTATIVE_KEYS.stopShift, kind: ACTION_KINDS.write, description: "Stop.", arguments: anything }, run: stopped });
    await catalog.execute({ key: REPRESENTATIVE_KEYS.startShift, args: { projectId: "p1" }, idempotencyKey: "k1" }, { onBehalf: { requester: REQUESTER, representative: "ana", delegation: null, agent: { sessionId: "s1", host: "claude", model: null } }, projectId: "p1" });
    open(catalog);
    const record = within(await screen.findByTestId("call-record"));
    await userEvent.click(record.getByRole("button", { name: "Stop the shift" }));
    expect(stopped).not.toHaveBeenCalled();
    await userEvent.click(within(await screen.findByRole("dialog", { name: "Stop the shift?" })).getByRole("button", { name: "Stop the shift" }));
    await waitFor(() => { expect(stopped).toHaveBeenCalledOnce(); });
    expect(await screen.findByRole("alert")).toHaveTextContent(/Something went wrong/);
  });

  it("refuses a grant, change or revoke an agent calls, and sends nothing", async () => {
    const catalog = open();
    await screen.findByRole("button", { name: "Revoke the delegation for Ana" });
    const agent = { onBehalf: { requester: REQUESTER, representative: "ana", delegation: null, agent: { sessionId: "s1", host: "claude", model: null } }, projectId: null };
    for (const [key, args] of [["delegation.grant", { level: "execute" }], ["delegation.change", { id: "d1", level: "execute" }], ["delegation.revoke", { id: "d1" }]] as const) {
      expect(await catalog.execute({ key, args, idempotencyKey: `agent-${key}` }, agent)).toMatchObject({ status: "rejected" });
    }
    expect(sent).toEqual([]);
  });

  it("shows who stood behind each call an agent made: the person, the representative and the agent, apart", async () => {
    const catalog = new ActionCatalog();
    catalog.register({ descriptor: { key: "assistant.shift.progress", kind: ACTION_KINDS.read, description: "Progress.", arguments: { type: "object", properties: {}, required: [], additionalProperties: false } }, run: () => ({ ticked: 1 }) });
    await catalog.execute({ key: "assistant.shift.progress", args: {}, idempotencyKey: "k1" }, { onBehalf: { requester: REQUESTER, representative: "ana", delegation: null, agent: { sessionId: "s1", host: "claude", model: "opus" } }, projectId: "p1" });
    open(catalog);
    const record = await screen.findByTestId("call-record");
    expect(record).toHaveAttribute("data-outcome", "done");
    const parts = within(record).getByTestId("on-behalf");
    expect(parts.querySelector("[data-part='requester']")).toHaveTextContent("You");
    await waitFor(() => { expect(parts.querySelector("[data-part='representative']")).toHaveTextContent("Ana"); });
    expect(parts.querySelector("[data-part='agent']")).toHaveTextContent("Claude Code · opus");
  });
});
