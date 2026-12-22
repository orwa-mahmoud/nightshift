import type { Delegation } from "@contracts/delegation";
import { DELEGATION_PATHS, PERSON_CLICK_HEADER, REQUESTER } from "@contracts/delegation";
import { ACTION_KINDS } from "@contracts/catalog";
import { ActionCatalog } from "@shared/catalog/catalog";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { characterOf, charactersOf } from "../../../test/characters";
import { type StubRequest, stubFetch } from "../../../test/fetch-stub";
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
  level: "approve",
  until: null,
  createdAt: "2026-12-13T09:00:00Z",
  revokedAt: null,
  ...overrides,
});

let delegations: Delegation[];
let sent: StubRequest[];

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
    stubFetch((request) => {
      const { url, method } = request;
      if (method !== "GET") {
        sent.push(request);
        if (method === "DELETE") delegations = delegations.map((delegation) => (DELEGATION_PATHS.delegation(delegation.id) === url ? { ...delegation, revokedAt: "2026-12-13T10:00:00Z" } : delegation));
        if (method === "POST") delegations = [...delegations, delegationOf("d2", { representative: null, level: "draft" })];
        return json({});
      }
      if (url === DELEGATION_PATHS.delegations) return json({ delegations });
      if (url === "/api/characters") return json(charactersOf([characterOf("ana", "Ana")]));
      if (url === "/api/projects") return json({ listPath: "/list", projects: [{ id: "p1", name: "harbor", path: "/work/harbor", state: "ready" }] });
      if (url === "/api/chat/sessions") return json({ hosts: ["claude"], sessions: [] });
      return json({ settings: {}, hasOwnBackground: false });
    });
  });

  afterEach(() => vi.unstubAllGlobals());

  it("grants and revokes only from the person's click, each carrying the person's header", async () => {
    open();
    await userEvent.click(await screen.findByRole("button", { name: "Let an agent act for you" }));
    const form = await screen.findByTestId("delegation-form");
    await userEvent.click(within(form).getByRole("radio", { name: /Prepares changes/ }));
    await userEvent.click(within(form).getByRole("button", { name: "Allow" }));
    await waitFor(() => { expect(sent).toHaveLength(1); });
    expect(sent[0]).toMatchObject({ url: DELEGATION_PATHS.delegations, method: "POST", body: { representative: null, level: "draft", projects: [], actions: [], sessions: [], decisions: false, until: null } });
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
    expect(within(form).getByRole("switch", { name: /^May answer decisions for you/ })).not.toBeChecked();
    await userEvent.click(within(form).getByRole("combobox", { name: "Changes" }));
    await userEvent.click(await screen.findByRole("option", { name: "Answer a decision" }));
    expect(within(form).queryByRole("switch")).toBeNull();
    await userEvent.click(within(form).getByRole("button", { name: "Allow" }));
    await waitFor(() => { expect(sent).toHaveLength(1); });
    expect(sent[0]).toMatchObject({ body: { actions: ["decision.answer"], decisions: true } });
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
    expect(parts.querySelector("[data-part='agent']")).toHaveTextContent("claude · opus");
  });
});
