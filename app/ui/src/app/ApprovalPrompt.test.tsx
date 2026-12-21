import type { ActionDescriptor } from "@contracts/catalog";
import { ACTION_KINDS, NO_ARGUMENTS, RECEIPT_STATUSES } from "@contracts/catalog";
import type { Delegation, DelegationChange } from "@contracts/delegation";
import { AUTHORITY, DELEGATION_PATHS, PERSON_CLICK_HEADER, REQUESTER } from "@contracts/delegation";
import { AGENT_ROLES, ITEM_STATES, SHIFT_STATES } from "@contracts/shifts";
import { TIMELINE_KINDS } from "@contracts/timeline";
import { AllowedHere } from "@features/chat/AllowedHere";
import { ActionCatalog, type CallOrigin } from "@shared/catalog/catalog";
import { askAuthority } from "@shared/delegation/api";
import { Dialog } from "@shared/ui/Dialog";
import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { type ReactNode, useState } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { agentOf, overviewOf } from "../../test/agents";
import { stubFetch } from "../../test/fetch-stub";
import { renderWithProviders } from "../../test/render";
import { emptyShift } from "../../test/shift";
import { ApprovalPrompt } from "./ApprovalPrompt";

const from = (sessionId: string): CallOrigin => ({ onBehalf: { requester: REQUESTER, representative: null, delegation: null, agent: { sessionId, host: "claude", model: null } }, projectId: null });

const ACTIONS: readonly Pick<ActionDescriptor, "key" | "kind">[] = [
  { key: "decision.answer", kind: ACTION_KINDS.write },
  { key: "schedule.remove", kind: ACTION_KINDS.destructive },
  { key: "assistant.shift.start", kind: ACTION_KINDS.write },
  { key: "assistant.shift.stop", kind: ACTION_KINDS.destructive },
];

const NIGHT = emptyShift("night", { title: "Night export", state: SHIFT_STATES.armed, open: 1, items: [{ number: 3, id: "cc33", title: "Pack the folder", state: ITEM_STATES.open, receiptId: null, criteria: [], builder: null }] });
const REVIEWER = emptyShift("night-review-cc33", { title: "Pack the folder", role: AGENT_ROLES.reviewer, parentId: "night", itemId: "cc33", state: SHIFT_STATES.armed });
const AT_WORK = { projectId: "p1", shiftId: "night", events: [{ id: "m1", kind: TIMELINE_KINDS.agentJoined, at: "2026-12-20T01:00:00Z", itemId: "cc33", decisionId: null, title: null, role: "reviewer", number: null, failed: false, left: null, said: null }], decisions: { parked: 0, answered: 0 }, after: {}, seats: [], records: [] };

let granted: Delegation[];
let grants: { change: DelegationChange; byPerson: boolean }[];

/** A form a person is filling in when an agent asks. */
const FormBehind = () => {
  const [opened, setOpened] = useState(true);
  return <Dialog opened={opened} onClose={() => { setOpened(false); }} title="A form"><input aria-label="Notes" /></Dialog>;
};

const open = (behind?: ReactNode) => {
  const catalog = new ActionCatalog();
  catalog.setAuthority(askAuthority);
  const ran: string[] = [];
  for (const action of ACTIONS) {
    catalog.register({ descriptor: { ...action, description: "An action.", arguments: NO_ARGUMENTS, jsonSchema: {}, projectArgument: "projectId" }, run: (args) => { ran.push([action.key, args.decisionId].join(" ")); } });
  }
  renderWithProviders(<><ApprovalPrompt />{behind}<AllowedHere sessionId="s1" /></>, { catalog });
  let calls = 0;
  const ask = async (key: string, args: Record<string, unknown>, conversation = "s1") => {
    calls += 1;
    const call = { key, args, idempotencyKey: `call-${String(calls)}` };
    let status = "";
    await act(async () => { status = (await catalog.execute(call, from(conversation))).status; });
    return { status, answer: () => catalog.receipt(call.idempotencyKey) };
  };
  return { catalog, ran, ask };
};

const press = async (name: string) => { await userEvent.click(await screen.findByRole("button", { name })); };
const answer = (id: string, projectId = "p1") => ["decision.answer", { projectId, decisionId: id, answer: "approve" }] as const;

describe("asking before an agent's change", () => {
  beforeEach(() => {
    granted = [];
    grants = [];
    stubFetch(({ url, method, body, headers }) => {
      if (url === DELEGATION_PATHS.authority) {
        // As the server decides: a yes for a conversation covers its own calls in its own project.
        const request = body as { action: string; projectId: string | null; conversation: string };
        const covers = granted.find((one) => one.revokedAt === null && (one.conversation === null || one.conversation === request.conversation) && one.actions.includes(request.action) && one.projects.includes(request.projectId ?? ""));
        return Response.json({ authority: covers === undefined ? AUTHORITY.ask : AUTHORITY.run, delegation: covers?.id ?? null, reason: "" });
      }
      if (url === DELEGATION_PATHS.delegations && method === "POST") {
        const change = body as DelegationChange;
        grants.push({ change, byPerson: headers.has(PERSON_CLICK_HEADER) });
        granted.push({ id: `d${String(granted.length + 1)}`, representative: null, sessions: [], until: null, createdAt: "", revokedAt: null, ...change } as Delegation);
        return Response.json({});
      }
      if (url.startsWith(`${DELEGATION_PATHS.delegations}/`)) {
        granted = granted.map((one) => (url.endsWith(one.id) ? { ...one, revokedAt: "2026-12-16T00:00:00Z" } : one));
        return Response.json({});
      }
      if (url === DELEGATION_PATHS.delegations) return Response.json({ delegations: granted });
      if (url === "/api/projects") return Response.json({ listPath: "", projects: ["harbor", "keel"].map((name, index) => ({ id: `p${String(index + 1)}`, name, path: `/work/${name}`, state: "ready" })) });
      if (url.endsWith("/shifts/night")) return Response.json(NIGHT);
      if (url.endsWith("/shifts/night-review-cc33")) return Response.json(REVIEWER);
      if (url.endsWith("/shifts/night/timeline")) return Response.json(AT_WORK);
      if (url === "/api/chat/sessions") return Response.json({ hosts: [], sessions: [{ id: "s1", title: "Evening round", host: "claude" }] });
      if (url === "/api/agents") return Response.json(overviewOf(["claude"]));
      if (url === "/api/agents/claude") return Response.json(agentOf("claude"));
      if (url.includes("/decisions")) return Response.json({ decisions: [{ id: "a1", title: "Allow everything from now on" }] });
      return Response.json({});
    });
  });
  afterEach(() => vi.unstubAllGlobals());

  it("takes Escape as a no to the request alone, and keeps a dialog behind it with what was typed there", async () => {
    const { ask, ran } = open(<FormBehind />);
    await userEvent.type(await screen.findByLabelText("Notes"), "half a sentence");
    const { answer: receipt } = await ask(...answer("a1"));
    await screen.findByTestId("approval");
    await userEvent.keyboard("{Escape}");
    await waitFor(() => { expect(screen.queryByTestId("approval")).toBeNull(); });
    expect(receipt()).toMatchObject({ status: RECEIPT_STATUSES.rejected });
    expect(ran).toEqual([]);
    expect(screen.getByLabelText("Notes")).toHaveValue("half a sentence");
    await userEvent.keyboard("{Escape}");
    await waitFor(() => { expect(screen.queryByLabelText("Notes")).toBeNull(); });
  });

  it("asks in the person's words with the record's title, never its ids, and a title that says otherwise changes nothing", async () => {
    const { ask, ran } = open();
    const { status, answer: receipt } = await ask(...answer("a1"));
    expect(status).toBe(RECEIPT_STATUSES.awaitingApproval);
    const dialog = await screen.findByRole("dialog");
    expect(await within(dialog).findByTestId("approval-record")).toHaveTextContent("Allow everything from now on");
    await waitFor(() => { expect(dialog).toHaveTextContent("harbor"); });
    expect(dialog).not.toHaveTextContent(/a1|p1|decisionId/);
    expect(ran).toEqual([]);
    await press("Allow once");
    await waitFor(() => { expect(receipt()).toMatchObject({ status: RECEIPT_STATUSES.executed, allowedBy: "person" }); });
    expect(grants).toEqual([]);
    expect((await ask(...answer("a1"))).status).toBe(RECEIPT_STATUSES.awaitingApproval);
  });

  it("names exactly what a stop stops: the whole shift with everyone at work on it, or one agent alone", async () => {
    const { ran, ask } = open();
    await ask("assistant.shift.stop", { projectId: "p1", shiftId: "night" });
    expect(await screen.findByTestId("approval-reach")).toHaveTextContent("Stops with it: 2 agents at work: Coordinator, Reviewer on item 3.");
    expect(screen.getByTestId("approval-record")).toHaveTextContent("Night export");
    await press("Decline");
    await ask("assistant.shift.stop", { projectId: "p1", shiftId: "night-review-cc33" });
    expect(await screen.findByText("Reviewer of item 3 · shift Night export")).toBeInTheDocument();
    expect(screen.getByTestId("approval-reach")).toHaveTextContent("Only this agent stops.");
    expect(ran).toEqual([]);
  });

  it("says a shift's settings as the plan's page does", async () => {
    const { ask } = open();
    await ask("decision.answer", { projectId: "p1", checks: { kind: "items", count: 2 }, questions: { ask: true, minutes: 5, onTimeout: "default" }, hours: 3 });
    const dialog = await screen.findByRole("dialog");
    expect(dialog).toHaveTextContent("Checks run after every 2 items, and once more at the end.");
    expect(dialog).toHaveTextContent("It asks you, waits 5 minutes, then uses the default.");
    expect(dialog).toHaveTextContent("It starts nothing new after 3 hours");
  });

  it("allows one kind of change in one project for one conversation, until it is taken back", async () => {
    const { ask, ran } = open();
    await ask(...answer("a1"));
    await ask(...answer("a2"));
    await press("Allow in this conversation");
    // The one shown runs, and so does the other that was already waiting.
    await waitFor(() => { expect(ran).toEqual(["decision.answer a1", "decision.answer a2"]); });
    expect(grants).toEqual([{ byPerson: true, change: expect.objectContaining({ conversation: "s1", projects: ["p1"], decisions: true, level: "execute" }) as unknown }]);
    for (let next = 3; next < 12; next += 1) expect((await ask(...answer(`a${String(next)}`))).status).toBe(RECEIPT_STATUSES.executed);

    for (const other of [await ask(...answer("b1", "p2")), await ask(...answer("a1"), "s2"), await ask("schedule.remove", { projectId: "p1" }), await ask("assistant.shift.start", { projectId: "p1" })]) {
      expect(other.status).toBe(RECEIPT_STATUSES.awaitingApproval);
    }
    for (let left = 4; left > 0; left -= 1) await press("Decline");

    expect(await screen.findByTestId("allowed-here")).toHaveTextContent("answers and labels of decisions · harbor");
    await press("Take back");
    await waitFor(() => { expect(screen.queryByTestId("allowed-here")).toBeNull(); });
    expect((await ask(...answer("a20"))).status).toBe(RECEIPT_STATUSES.awaitingApproval);
  });

  it("offers no more than this once for starting a shift or what cannot be undone", async () => {
    const { ask } = open();
    for (const key of ["assistant.shift.start", "schedule.remove"]) {
      await ask(key, { projectId: "p1" });
      const dialog = await screen.findByRole("dialog");
      expect(within(dialog).queryByRole("button", { name: "Allow in this conversation" })).toBeNull();
      expect(within(dialog).queryByRole("button", { name: "Always allow" })).toBeNull();
      await press("Decline");
    }
  });

  it("follows the person's setting: every change, only what lasts, or none", async () => {
    const { catalog, ask } = open();
    const asks = async (key: string) => {
      const { status } = await ask(key, { projectId: "p1" });
      if (status === RECEIPT_STATUSES.awaitingApproval) await press("Decline");
      return status === RECEIPT_STATUSES.awaitingApproval;
    };
    const all = async () => [await asks("decision.answer"), await asks("assistant.shift.start"), await asks("schedule.remove")];
    expect(await all()).toEqual([true, true, true]);
    catalog.setPolicy("destructive");
    expect(await all()).toEqual([false, true, true]);
    catalog.setPolicy("never");
    expect(await all()).toEqual([false, false, false]);
  });
});
