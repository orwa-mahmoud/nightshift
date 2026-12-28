import { RECEIPT_STATUSES } from "@contracts/catalog";
import { REQUESTER } from "@contracts/delegation";
import { type Decision, DECISION_STATES, type DecisionState } from "@contracts/plans";
import { ActionCatalog, type CallOrigin } from "@shared/catalog/catalog";
import { AUTHORITY } from "@contracts/delegation";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { createMemoryRouter, RouterProvider } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { renderWithProviders } from "../../../test/render";
import { stubFetch } from "../../../test/fetch-stub";
import { DecisionActions } from "./DecisionActions";
import { WALK_ACTIONS } from "./WalkActions";
import { DecisionsList } from "./DecisionsList";
import { DECISIONS_PAGE_PATHS, ONE_BY_ONE, oneByOnePath } from "./paths";

const decision = (id: string, title: string, priority: string | null): Decision => ({
  id, title, priority, kind: "decision", status: "open", state: DECISION_STATES.open, shift: "dusk", item: "n2co", by: "", computer: "", created: "2026-12-15 20:00 (UTC+04:00)", answered: "", answeredAt: "", answer: "",
  archived: false, notice: false, text: `About ${title}.\n\n**Default:** keep it.`, path: `.nightshift/inbox/decisions/x-${id}.md`, receipt: null, ask: null, itemTitle: null, followUp: false, tags: [],
});

const label = (key: string, name: string) => ({ key, name, when: "", color: "red", hidden: false });
const STATE_OF: Readonly<Record<string, DecisionState>> = { approve: DECISION_STATES.approved, reject: DECISION_STATES.rejected, answer: DECISION_STATES.answered, later: DECISION_STATES.later, "follow-up": DECISION_STATES.followUp, ignore: DECISION_STATES.ignored };

let records: Map<string, Decision>;
let answers: { id: string; answer: string; note: string | undefined }[];

const change = (id: string, to: Partial<Decision>) => {
  const before = records.get(id);
  if (before === undefined) throw new Error(`no decision ${id}`);
  const after = { ...before, ...to };
  records.set(id, after);
  return after;
};

/** The records after an answer, written as the runtime writes them; the first answer stays. */
const answered = (id: string, body: { answer: string; note?: string; plan?: string }): Response => {
  if (records.get(id)?.state !== DECISION_STATES.open) return Response.json({ error: "decision-answered", decision: records.get(id) }, { status: 409 });
  answers.push({ id, answer: body.answer, note: body.note });
  const took = { "follow-up": `[${body.plan ?? ""}](../../plans/evening-work/items/01-ask-again-aa11.md)`, later: `Put off into the draft [Draft of ${id}](../../staging/drafts/draft-of-${id}-dr${id}.md).` }[body.answer] ?? "";
  return Response.json({ decision: change(id, { state: STATE_OF[body.answer] ?? DECISION_STATES.open, answer: body.note ?? "", text: `${records.get(id)?.text ?? ""}\n\n## Answer\n\n${took}` }) });
};

const AGENT: CallOrigin = { onBehalf: { requester: REQUESTER, representative: null, delegation: null, agent: { sessionId: "s1", host: "claude", model: null } }, projectId: null };

const open = (path: string) => {
  const catalog = new ActionCatalog();
  catalog.setAuthority(() => Promise.resolve({ authority: AUTHORITY.run, delegation: null, reason: "allowed" }));
  const frame = (element: React.ReactNode) => <><DecisionActions beside={() => undefined} />{element}</>;
  const router = createMemoryRouter([{ path: "/", element: frame(<p>Home</p>) }, { path: DECISIONS_PAGE_PATHS.all, element: frame(<DecisionsList tableId="all" showProject />) }, { path: "/projects/:projectId", element: frame(<DecisionsList tableId="p1" projectId="p1" showProject={false} />) }], { initialEntries: [path] });
  renderWithProviders(<RouterProvider router={router} />, { catalog });
  let calls = 0;
  const say = async (key: string, args: Record<string, unknown>): Promise<Record<string, unknown>> => {
    calls += 1;
    const receipt = await catalog.execute({ key, args, idempotencyKey: `agent-${String(calls)}` }, AGENT);
    expect(receipt).toMatchObject({ status: RECEIPT_STATUSES.executed });
    return receipt.result as Record<string, unknown>;
  };
  return { catalog, router, say };
};

const question = async (title: string) => { await waitFor(() => { expect(screen.getByTestId("decision-view")).toHaveTextContent(`About ${title}.`); }); };
/** Presses a button of the open decision: the list behind it has the same ones on its cards. */
const press = async (name: string) => { await userEvent.click(await within(await screen.findByTestId("record-full")).findByRole("button", { name })); };

describe("going through decisions one by one", () => {
  beforeEach(() => {
    sessionStorage.clear();
    answers = [];
    records = new Map([decision("a1", "Lamp", null), decision("b2", "Bell", "high"), decision("c3", "Rope", null), decision("d4", "Buoy", "low")].map((one) => [one.id, one]));
    stubFetch(({ url, method, body }) => {
      const [, id = "", labels] = /\/decisions\/([^/?]+)(\/labels)?$/.exec(url) ?? [];
      if (method === "POST" && labels !== undefined) return Response.json({ decision: change(id, body as Partial<Decision>) });
      if (method === "POST") return answered(id, body as { answer: string });
      if (url === "/api/projects") return Response.json({ listPath: "/list", projects: [{ id: "p1", name: "harbor", path: "/work/harbor", state: "ready" }] });
      if (url.endsWith("/labels")) return Response.json({ priorities: [label("high", "High"), label("low", "Low")], tags: [] });
      if (url.includes("/plans")) return Response.json({ plans: [] });
      return Response.json({ decisions: [...records.values()] });
    });
  });
  afterEach(() => vi.unstubAllGlobals());

  it("goes by clicks: the most urgent first, each result shown, and one passed over comes back", async () => {
    open(oneByOnePath("p1"));
    await question("Bell");
    await press("Approve");
    await question("Buoy");
    expect(within(screen.getByRole("dialog")).getByTestId("decision-saved")).toHaveTextContent("ApprovedBell");
    await press("Next record");
    await question("Lamp");
    await press("Approve");
    await question("Rope");
    await press("Approve");
    const summary = await screen.findByTestId("one-by-one-summary");
    expect(summary).toHaveTextContent("1 still open");
    await userEvent.click(within(summary).getByRole("button", { name: "Go on" }));
    await question("Buoy");
    expect(answers.map((one) => one.id)).toEqual(["b2", "a1", "c3"]);
  });

  it("keeps up with a conversation from any page: what is said is filled in, saved, and the next one is told", async () => {
    const { router, say } = open("/");
    const first = await say(WALK_ACTIONS.start, { projectId: "" });
    expect(router.state.location.pathname).toBe(DECISIONS_PAGE_PATHS.all);
    expect(router.state.location.search).toContain(ONE_BY_ONE);
    expect(first).toMatchObject({ position: 1, of: 4, stillOpen: 4, onThePage: { decisionId: "b2", folder: "/work/harbor", priorities: ["High", "Low"] } });
    await question("Bell");
    await say(WALK_ACTIONS.fill, { decisionId: "b2", answer: "reject", note: "it rings twice" });
    expect(await screen.findByLabelText("Why (optional, the shift reads this)")).toHaveValue("it rings twice");
    expect(answers).toEqual([]);

    const second = await say("decision.answer", { projectId: "p1", decisionId: "b2", answer: "reject", note: "it rings twice" });
    expect(second).toMatchObject({ justSaved: { decision: "Bell", state: "rejected", said: "it rings twice" }, onThePage: { decisionId: "d4" } });
    await question("Buoy");
    const third = await say("decision.answer", { projectId: "p1", decisionId: "d4", answer: "later", priority: "High" });
    expect(records.get("d4")?.priority).toBe("high");
    expect(third).toMatchObject({ onThePage: { decisionId: "a1" } });
    await say("decision.answer", { projectId: "p1", decisionId: "a1", answer: "follow-up", plan: "Evening work", newPlan: true });
    const done = await say("decision.answer", { projectId: "p1", decisionId: "c3", answer: "answer", note: "use the long one" });
    expect(done).toMatchObject({
      finished: true,
      decided: [{ decision: "Bell" }, { decision: "Rope", said: "use the long one" }],
      joinedPlans: [{ decision: "Lamp", wentTo: { title: "Evening work", link: "/projects/p1/plans/evening-work" } }],
      becameDrafts: [{ decision: "Buoy", wentTo: { title: "Draft of d4", link: "/projects/p1?tab=drafts&highlight=draft%3Adrd4" } }],
      stillOpen: [],
    });
    expect(await screen.findByRole("link", { name: "Open Evening work" })).toHaveAttribute("href", "/projects/p1/plans/evening-work");
  });

  it("passes by one filed with its shift, unless it is named", async () => {
    change("b2", { archived: true });
    const { say } = open("/");
    expect(await say(WALK_ACTIONS.start, { projectId: "p1" })).toMatchObject({ of: 3, onThePage: { decisionId: "d4" } });
    expect(await say(WALK_ACTIONS.start, { projectId: "p1", decisionIds: ["b2"] })).toMatchObject({ of: 1, onThePage: { decisionId: "b2" } });
  });

  it("covers only the decisions named when a longer walk is under way, and keeps what was typed", async () => {
    const { say } = open("/");
    expect(await say(WALK_ACTIONS.start, { projectId: "p1" })).toMatchObject({ of: 4 });
    await say(WALK_ACTIONS.fill, { decisionId: "b2", answer: "reject", note: "it rings twice" });
    expect(await say(WALK_ACTIONS.start, { projectId: "p1", decisionIds: ["b2", "d4"] })).toMatchObject({ of: 2, stillOpen: 2, onThePage: { decisionId: "b2", form: { note: "it rings twice" } } });
  });

  it("refuses to go through a decision nobody knows, or to fill in a plan nobody has, and names the ones there are", async () => {
    const { catalog, say } = open("/");
    const refused = async (key: string, args: Record<string, unknown>) => (await catalog.execute({ key, args, idempotencyKey: `refused-${key}` }, AGENT)).detail;
    expect(await refused(WALK_ACTIONS.start, { projectId: "p1", decisionIds: ["b2", "bell"] })).toContain("b2 (Bell)");
    await say(WALK_ACTIONS.start, { projectId: "p1" });
    expect(await refused(WALK_ACTIONS.fill, { decisionId: "b2", answer: "follow-up", plan: "Evning work" })).toContain("there is no waiting plan named Evning work");
    expect(await say(WALK_ACTIONS.fill, { decisionId: "b2", answer: "follow-up", plan: "Evening work", newPlan: true })).toMatchObject({ form: { plan: "Evening work" } });
  });

  it("never answers one twice: another window's answer stays, and the walk passes it by", async () => {
    const { catalog, say } = open("/");
    await say(WALK_ACTIONS.start, { projectId: "p1" });
    await question("Bell");
    change("b2", { state: DECISION_STATES.rejected, answer: "by hand" });
    change("d4", { state: DECISION_STATES.approved });
    const late = await catalog.execute({ key: "decision.answer", args: { projectId: "p1", decisionId: "b2", answer: "approve" }, idempotencyKey: "late" }, AGENT);
    expect(late).toMatchObject({ status: RECEIPT_STATUSES.failed, code: "decision-answered" });
    expect(await say(WALK_ACTIONS.step, { to: "here" })).toMatchObject({ onThePage: { decisionId: "b2", state: "rejected", answered: { said: "by hand" } } });
    // On its way to the next open one the walk passes Buoy, which another window answered.
    expect(await say(WALK_ACTIONS.step, { to: "next" })).toMatchObject({ onThePage: { decisionId: "a1" } });
    await question("Lamp");
    expect(answers).toEqual([]);
  });

  it("does the rest later after asking, and comes back to where it was left after the window reloads", async () => {
    const first = open(oneByOnePath("p1"));
    await question("Bell");
    await userEvent.type(screen.getByLabelText("Note (optional)"), "half said");
    expect(await first.say(WALK_ACTIONS.step, { to: "here" })).toMatchObject({ onThePage: { form: { note: "half said" } } });
    await first.say(WALK_ACTIONS.step, { to: "stop" });
    expect(await screen.findByTestId("one-by-one-summary")).toHaveTextContent("4 still open");
    await press("Go on");
    await question("Bell");
    expect(screen.getByLabelText("Note (optional)")).toHaveValue("half said");
    await press("Approve");
    await question("Buoy");
    await press("Do the rest later");
    expect(answers).toHaveLength(1);
    await press("Put 3 off");
    expect(await screen.findByTestId("one-by-one-summary")).toHaveTextContent("Everything here is answered");
    expect(answers.map((one) => one.answer)).toEqual(["approve", "later", "later", "later"]);
  });
});
