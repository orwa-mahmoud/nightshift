import type { ActionDescriptor, HeldCall } from "@contracts/catalog";
import { ACTION_KINDS, ASK_ANSWERS, NO_ARGUMENTS, RECEIPT_STATUSES } from "@contracts/catalog";
import { CHAT_PATHS } from "@contracts/chat";
import type { Delegation } from "@contracts/delegation";
import { DELEGATION_PATHS, PERSON_CLICK_HEADER } from "@contracts/delegation";
import { AGENT_ROLES, ITEM_STATES, SHIFT_STATES } from "@contracts/shifts";
import { TIMELINE_KINDS } from "@contracts/timeline";
import { AskMode } from "@features/chat/AskMode";
import { ApprovalCard } from "@shared/approval/ApprovalCard";
import { useAsksOf } from "@shared/approval/asks";
import { ShiftTargetProvider } from "@shared/approval/shift-target";
import { ActionCatalog } from "@shared/catalog/catalog";
import { Dialog } from "@shared/ui/Dialog";
import { act, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { agentOf, overviewOf } from "../../test/agents";
import { stubFetch } from "../../test/fetch-stub";
import { renderWithProviders } from "../../test/render";
import { emptyShift } from "../../test/shift";
import { ApprovalPrompt } from "./ApprovalPrompt";
import { ShiftTarget } from "./ShiftTarget";

const NIGHT = emptyShift("night", { title: "Night export", state: SHIFT_STATES.armed, open: 1, items: [{ number: 3, id: "cc33", title: "Pack the folder", state: ITEM_STATES.open, closing: null, ownerMarked: false, receiptId: null, criteria: [], builder: null }] });
const REVIEWER = emptyShift("night-review-cc33", { title: "Pack the folder", role: AGENT_ROLES.reviewer, parentId: "night", itemId: "cc33", state: SHIFT_STATES.armed });
const AT_WORK = { projectId: "p1", shiftId: "night", events: [{ id: "m1", kind: TIMELINE_KINDS.agentJoined, at: "2026-12-20T01:00:00Z", itemId: "cc33", decisionId: null, title: null, role: "reviewer", number: null, failed: false, left: null, said: null }], decisions: { parked: 0, answered: 0 }, after: {}, seats: [], records: [] };

const held = (key: string, args: Record<string, unknown>, more: Partial<HeldCall> = {}): HeldCall => {
  const kind: ActionDescriptor["kind"] = key.endsWith("remove") ? ACTION_KINDS.destructive : ACTION_KINDS.write;
  return {
    callId: "c1",
    call: { key, args, idempotencyKey: "k1" },
    descriptor: { key, kind, description: "An action.", arguments: NO_ARGUMENTS, jsonSchema: {}, projectArgument: "projectId" },
    mode: "approve",
    about: { projectId: "p1", records: [], subject: null },
    sessionId: "s1",
    projectId: "p1",
    onBehalf: null,
    at: "2026-12-20T01:00:00Z",
    ...more,
  };
};
const DECISION = held("decision.answer", { projectId: "p1", decisionId: "a1", answer: "approve" }, { about: { projectId: "p1", records: ["Allow everything from now on"], subject: "Allow everything from now on" } });

/** What the server holds, and what it was told, in the order it came. */
let asks: HeldCall[];
let granted: Delegation[];
let told: { path: string; body: unknown; byPerson: boolean }[];
let failing: boolean;

/** The cards of one conversation, as its thread shows them. */
const Cards = () => <>{useAsksOf("s1").map((ask) => <ApprovalCard key={ask.callId} ask={ask} agent="Claude Code" />)}</>;

/** A form a person is filling in when an agent asks. */
const FormBehind = () => {
  const [opened, setOpened] = useState(true);
  return <Dialog opened={opened} onClose={() => { setOpened(false); }} title="A form"><input aria-label="Notes" /></Dialog>;
};

const open = (...waiting: HeldCall[]) => {
  asks = waiting;
  const catalog = new ActionCatalog();
  renderWithProviders(<ShiftTargetProvider value={ShiftTarget}><ApprovalPrompt /><Cards /></ShiftTargetProvider>, { catalog });
  return catalog;
};
const press = async (name: string) => { await userEvent.click(await screen.findByRole("button", { name })); };

describe("asking before an agent's change", () => {
  beforeEach(() => {
    asks = [];
    granted = [];
    told = [];
    failing = false;
    stubFetch(({ url, method, body, headers }) => {
      if (method === "POST") told.push({ path: url, body, byPerson: headers.has(PERSON_CLICK_HEADER) });
      if (url === CHAT_PATHS.catalogAsks) return Response.json({ asks, sessions: [] });
      if (url === CHAT_PATHS.catalogAsk("c1")) {
        if (failing) return Response.json({ error: { code: "internal", message: "no" } }, { status: 500 });
        asks = asks.filter((one) => one.callId !== "c1");
        return Response.json({});
      }
      if (url.startsWith(`${DELEGATION_PATHS.delegations}/`)) {
        granted = granted.map((one) => ({ ...one, revokedAt: "2026-12-16T00:00:00Z" }));
        return Response.json({});
      }
      if (url === DELEGATION_PATHS.delegations) return Response.json({ delegations: granted });
      if (url === "/api/projects") return Response.json({ listPath: "", projects: ["harbor", "keel"].map((name, index) => ({ id: `p${String(index + 1)}`, name, path: `/work/${name}`, state: "ready" })) });
      if (url.endsWith("/shifts/night")) return Response.json(NIGHT);
      if (url.endsWith("/shifts/night-review-cc33")) return Response.json(REVIEWER);
      if (url.endsWith("/shifts/night/timeline")) return Response.json(AT_WORK);
      if (url === "/api/projects/p1/drafts") return Response.json({ drafts: [{ id: "d2", title: "Export first" }], unreadable: [] });
      if (url === "/api/agents") return Response.json(overviewOf(["claude"]));
      if (url === "/api/agents/claude") return Response.json(agentOf("claude"));
      return Response.json({});
    });
  });
  afterEach(() => vi.unstubAllGlobals());

  it("asks in the conversation with the record's title and project, never its ids, and sends one answer", async () => {
    open(DECISION);
    const card = await screen.findByTestId("approval");
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(card).toHaveTextContent("Allow everything from now on");
    await waitFor(() => { expect(card).toHaveTextContent("harbor"); });
    expect(card).not.toHaveTextContent(/a1|p1|decisionId/);
    await press("Allow once");
    await waitFor(() => { expect(screen.queryByTestId("approval")).toBeNull(); });
    expect(told).toEqual([{ path: CHAT_PATHS.catalogAsk("c1"), body: { answer: ASK_ANSWERS.once }, byPerson: true }]);
  });

  it("keeps every waiting request on screen, each with its own answers", async () => {
    open(DECISION, held("draft.save", { projectId: "p1", title: "Load the letters early" }, { callId: "c2" }));
    expect(await screen.findAllByTestId("approval")).toHaveLength(2);
    expect(screen.getAllByRole("button", { name: "Decline" })).toHaveLength(2);
  });

  it("keeps the card and says so when the answer did not go through, so it can be given again", async () => {
    failing = true;
    open(DECISION);
    await press("Decline");
    expect(await screen.findByRole("alert")).toBeInTheDocument();
    failing = false;
    await press("Decline");
    await waitFor(() => { expect(screen.queryByTestId("approval")).toBeNull(); });
  });

  it("allows one kind of change in one project for the conversation, in the one answer it sends", async () => {
    open(DECISION);
    await press("Allow in this conversation");
    await waitFor(() => { expect(told).toHaveLength(1); });
    expect(told[0]).toMatchObject({ path: CHAT_PATHS.catalogAsk("c1"), byPerson: true, body: { answer: ASK_ANSWERS.conversation, delegation: { conversation: "s1", projects: ["p1"], decisions: true, level: "execute" } } });
  });

  it("offers no more than this once for starting a shift or what cannot be undone", async () => {
    open(held("assistant.shift.start", { projectId: "p1" }), held("schedule.remove", { projectId: "p1" }, { callId: "c2" }));
    expect(await screen.findAllByRole("button", { name: "Allow once" })).toHaveLength(2);
    expect(screen.queryByRole("button", { name: "Allow in this conversation" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Always allow" })).toBeNull();
  });

  it("names exactly what a stop stops: the whole shift with everyone at work on it, or one agent alone", async () => {
    open(held("assistant.shift.stop", { projectId: "p1", shiftId: "night" }), held("assistant.shift.stop", { projectId: "p1", shiftId: "night-review-cc33" }, { callId: "c2" }));
    expect(await screen.findByText("Stops with it: 2 agents at work: Coordinator, Reviewer on item 3.")).toBeInTheDocument();
    expect(screen.getByText("Night export")).toBeInTheDocument();
    expect(await screen.findByText("Reviewer of item 3 · shift Night export")).toBeInTheDocument();
    expect(screen.getByText(/Only this agent stops\./)).toBeInTheDocument();
  });

  it("says a shift's settings as the plan's page does", async () => {
    open(held("decision.answer", { projectId: "p1", checks: { kind: "items", count: 2 }, questions: { ask: true, minutes: 5, onTimeout: "default" }, hours: 3 }));
    const card = await screen.findByTestId("approval");
    expect(card).toHaveTextContent("Checks run after every 2 items, and once more at the end.");
    expect(card).toHaveTextContent("It asks you, waits 5 minutes, then uses the default.");
    expect(card).toHaveTextContent("It starts nothing new after 3 hours");
  });

  it("names the council and who a message to it goes to, never their ids", async () => {
    open(held("council.message", { text: "Which one is safer?", action: "compare", to: ["seat-ana"] }, { about: { projectId: "p1", records: ["Export plan"], subject: "Export plan", names: { "seat-ana": "Ana" } } }));
    const card = await screen.findByTestId("approval");
    expect(card).toHaveTextContent("Export plan");
    expect(card).toHaveTextContent("Ana");
    expect(card).not.toHaveTextContent("seat-ana");
  });

  it("says a disputed action by what it did, never by its id", async () => {
    open(held("attestation.dispute", { actionId: "act-7f3", reason: "Nobody approved this" }, { about: { projectId: "p1", records: [], subject: null, names: { "act-7f3": "plan.approved" } } }));
    const card = await screen.findByTestId("approval");
    expect(card).toHaveTextContent("Approve a plan");
    expect(card).not.toHaveTextContent("act-7f3");
  });

  it("says what a change touches when the record's name could not be read", async () => {
    open(held("session.delete", { sessionIds: ["s7"] }, { about: { projectId: null, records: [], subject: null } }));
    expect(await screen.findByTestId("approval")).toHaveTextContent("s7");
  });

  it("asks over the app for what no conversation holds, and takes Escape as a no to it alone", async () => {
    asks = [{ ...DECISION, sessionId: null }];
    renderWithProviders(<ShiftTargetProvider value={ShiftTarget}><FormBehind /><ApprovalPrompt /><Cards /></ShiftTargetProvider>);
    await screen.findByTestId("approval");
    await userEvent.keyboard("{Escape}");
    await waitFor(() => { expect(screen.queryByTestId("approval")).toBeNull(); });
    expect(told).toMatchObject([{ body: { answer: ASK_ANSWERS.declined } }]);
    expect(screen.getByLabelText("Notes")).toBeInTheDocument();
  });

  it("asks over the app for a call only this page holds, by the setting for agents outside the app", async () => {
    const catalog = open();
    const run = vi.fn();
    catalog.register({ descriptor: held("draft.save", {}).descriptor, run });
    const execute = async (idempotencyKey: string) => {
      let status = "";
      await act(async () => { status = (await catalog.execute({ key: "draft.save", args: { projectId: "p1" }, idempotencyKey })).status; });
      return status;
    };
    expect(await execute("one")).toBe(RECEIPT_STATUSES.awaitingApproval);
    await screen.findByRole("dialog");
    await press("Allow once");
    await waitFor(() => { expect(run).toHaveBeenCalledTimes(1); });
    catalog.setPolicy("destructive");
    expect(await execute("two")).toBe(RECEIPT_STATUSES.executed);
  });

  it("tells a new draft that waits for another apart from a change to that other one", async () => {
    const catalog = open();
    catalog.register({ descriptor: held("draft.save", {}).descriptor, run: vi.fn() });
    await act(async () => { await catalog.execute({ key: "draft.save", args: { projectId: "p1", title: "Night mode", after: ["d2"] }, idempotencyKey: "new" }); });
    const dialog = await screen.findByRole("dialog");
    expect(dialog).toHaveTextContent("Write a new draft");
    expect(dialog).toHaveTextContent("Export first");
    expect(screen.queryByTestId("approval-record")).toBeNull();
  });

  it("lists what a conversation may change without asking in its mode's menu, until it is taken back", async () => {
    granted = [{ id: "d1", representative: null, sessions: [], until: null, createdAt: "", revokedAt: null, conversation: "s1", projects: ["p1"], actions: ["decision.answer", "decision.label"], decisions: true, level: "execute" } as unknown as Delegation];
    const chosen = vi.fn();
    renderWithProviders(<AskMode sessionId="s1" mode="writes" agent="Cursor" onChange={chosen} />);
    await userEvent.click(await screen.findByTestId("chat-mode"));
    expect(await screen.findByTestId("allowed-here")).toHaveTextContent("answers and labels of decisions · harbor");
    await userEvent.click(screen.getByRole("radio", { name: /^Never/ }));
    expect(chosen).toHaveBeenCalledWith("never");
    await userEvent.click(screen.getByRole("button", { name: /^Take back/ }));
    await waitFor(() => { expect(screen.queryByTestId("allowed-here")).toBeNull(); });
  });
});
