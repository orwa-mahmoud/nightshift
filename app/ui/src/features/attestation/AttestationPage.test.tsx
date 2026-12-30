import type { ActionPayload, KeyChange, RosterKey, Verification, VerifiedAction } from "@contracts/attestation";
import { AGENT_PATHS } from "@contracts/agents";
import { ATTESTATION_PATHS, VERIFICATIONS } from "@contracts/attestation";
import { PERSON_CLICK_HEADER, REQUESTER } from "@contracts/delegation";
import { PLAN_PATHS } from "@contracts/plans";
import { ActionCatalog } from "@shared/catalog/catalog";
import { fillPath } from "@shared/api/paths";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { type StubRequest, stubFetch } from "../../../test/fetch-stub";
import { halfType } from "../../../test/half-type";
import { renderWithProviders } from "../../../test/render";
import { AttestationPage } from "./AttestationPage";

const json = (body: unknown, status = 200) => new Response(JSON.stringify(body), { status, headers: { "content-type": "application/json" } });

const PROJECT = "p1";
const path = (template: string) => fillPath(template, { projectId: PROJECT });

const payloadOf = (actionId: string, overrides: Partial<ActionPayload> = {}): ActionPayload => ({
  v: 1,
  action: "item.approve",
  actionId,
  workspace: "harbor",
  targets: ["punch-list.md#4"],
  revision: "sha256:aa11",
  outcome: "approved",
  at: "2026-12-13T09:00:00Z",
  actor: "ana",
  role: "approved",
  character: null,
  delegation: null,
  agent: null,
  keyId: "k-ana",
  ...overrides,
});

const actionOf = (actionId: string, verification: Verification, overrides: Partial<VerifiedAction> = {}, payload: Partial<ActionPayload> = {}): VerifiedAction => ({
  payload: payloadOf(actionId, payload),
  computer: "",
  verification,
  reason: `reason for ${actionId}`,
  uncertainTiming: false,
  introduced: null,
  conflicts: [],
  authority: null,
  required: false,
  ...overrides,
});

const keyOf = (keyId: string, overrides: Partial<RosterKey> = {}): RosterKey => ({
  keyId,
  firstSeen: false,
  knownSince: null,
  broughtBy: null,
  person: "ana",
  fingerprint: "SHA256:AbCd1234",
  kind: "device",
  addedAt: "2026-12-01T09:00:00Z",
  revokedAt: null,
  replacedBy: null,
  authorizedBy: "recovery",
  trustedByMe: false,
  trusted: false,
  mine: true,
  label: "laptop",
  here: false,
  grant: null,
  ...overrides,
});

let actions: VerifiedAction[];
let alerts: VerifiedAction[];
let keys: RosterKey[];
let missingHistory: string[];
let required: string[];
let sent: StubRequest[];

const open = (catalog = new ActionCatalog()) => {
  renderWithProviders(
    <MemoryRouter>
      <AttestationPage />
    </MemoryRouter>,
    { catalog },
  );
  return catalog;
};

const cardOf = async (actionId: string, within_: HTMLElement | Document = document): Promise<HTMLElement> =>
  waitFor(() => {
    const card = [...within_.querySelectorAll<HTMLElement>("[data-testid='attested-action']")].find((node) => node.dataset.action === actionId);
    if (card === undefined) throw new Error(`no card for ${actionId}`);
    return card;
  });

const keyCardOf = async (keyId: string): Promise<HTMLElement> =>
  waitFor(() => {
    const card = screen.getAllByTestId("roster-key").find((node) => node.dataset.key === keyId);
    if (card === undefined) throw new Error(`no key ${keyId}`);
    return card;
  });

const keyChanges = (): KeyChange[] => sent.filter((request) => request.url === path(ATTESTATION_PATHS.keyChange)).map((request) => request.body as KeyChange);

describe("the signatures page", () => {
  beforeEach(() => {
    actions = [];
    alerts = [];
    keys = [];
    missingHistory = [];
    required = [];
    sent = [];
    stubFetch((request) => {
      const { url, method } = request;
      if (method !== "GET") {
        sent.push(request);
        if (url === path(ATTESTATION_PATHS.dispute)) {
          const { actionId } = request.body as { actionId: string };
          // The server records the dispute beside the original, which it now classifies as disputed.
          actions = actions.map((action) => (action.payload.actionId === actionId ? { ...action, verification: "disputed" } : action));
          alerts = alerts.filter((action) => action.payload.actionId !== actionId);
        }
        return json({});
      }
      if (url === "/api/projects") return json({ listPath: "/list", projects: [{ id: PROJECT, name: "harbor", path: "/work/harbor", state: "ready" }] });
      if (url === path(ATTESTATION_PATHS.verify)) return json({ actions, missingHistory, incomplete: true });
      if (url === path(ATTESTATION_PATHS.alerts)) return json({ actions: alerts });
      if (url === path(ATTESTATION_PATHS.keys)) return json({ person: keys.find((key) => key.mine)?.person ?? null, keys });
      if (url === path(PLAN_PATHS.settings)) return json({ settings: [{ name: "signing.require", value: required }] });
      if (url === AGENT_PATHS.agents) return json({ hosts: [], titles: { codex: "Codex" } });
      if (url === "/api/chat/sessions") return json({ hosts: ["claude"], sessions: [{ id: "s1", host: "claude", connection: null, model: null, effort: null, purpose: "chat", projectId: null, shiftId: null, title: "Release helper", state: "idle", createdAt: "2026-12-13T08:00:00Z" }] });
      return json({ settings: {}, hasOwnBackground: false });
    });
  });

  afterEach(() => vi.unstubAllGlobals());

  it("shows each of the seven classifications as its own state, and says what no signature proves", async () => {
    actions = VERIFICATIONS.map((verification) => actionOf(`a-${verification}`, verification));
    open();
    for (const verification of VERIFICATIONS) {
      const card = await cardOf(`a-${verification}`);
      expect(card).toHaveAttribute("data-verification", verification);
      expect(within(card).getByTestId("verification")).toHaveAttribute("data-verification", verification);
    }
    // Seven names, none shared, so no state reads as another.
    const names = screen.getAllByTestId("verification").map((badge) => badge.textContent);
    expect(new Set(names).size).toBe(VERIFICATIONS.length);
    const summary = screen.getByTestId("verification-summary");
    for (const verification of VERIFICATIONS) expect(summary.querySelector(`[data-verification='${verification}']`)).toHaveAttribute("data-count", "1");
    expect(screen.getByTestId("verification-limits")).toHaveTextContent(/not that the work is complete/);
    expect(screen.getByTestId("verification-limits")).toHaveTextContent(/knows only the revocations it has seen/);
  });

  it("keeps the introducing commit apart from who signed, and shows conflicts, uncertain timing and missing history", async () => {
    actions = [
      actionOf(
        "a1",
        "verified",
        { introduced: { commit: "c0ffee1", author: "Sam Committer", pullRequest: "#42" }, conflicts: ["a2"], uncertainTiming: true, computer: "laptop" },
        { actor: "ana", keyId: "k-ana", character: { id: "rex", name: "Rex", controlledBy: "bo" }, agent: { sessionId: "s9", host: "codex", model: "gpt" }, delegation: "d1" },
      ),
      actionOf("a2", "verified", {}, { actor: "bo", keyId: "k-bo", outcome: "rejected" }),
    ];
    missingHistory = ["streams/carla.jsonl"];
    open();
    const card = await cardOf("a1");
    const signed = within(card).getByTestId("signed-by");
    const introduced = within(card).getByTestId("introduced-by");
    expect(signed).toHaveTextContent("ana (laptop)");
    expect(signed).toHaveTextContent("k-ana");
    expect(signed).toHaveTextContent("As Rex, controlled by bo");
    expect(signed).toHaveTextContent("Codex · gpt · session s9");
    expect(signed).toHaveTextContent("d1");
    expect(signed).not.toHaveTextContent("Sam Committer");
    expect(introduced).toHaveTextContent("c0ffee1");
    expect(introduced).toHaveTextContent("Sam Committer");
    expect(introduced).toHaveTextContent("#42");
    expect(introduced).not.toHaveTextContent("k-ana");
    expect(within(card).getByTestId("conflicts")).toHaveTextContent("bo: rejected");
    expect(within(card).getByTestId("uncertain-timing")).toBeInTheDocument();
    expect(within(await cardOf("a2")).queryByTestId("uncertain-timing")).toBeNull();
    expect(screen.getByTestId("missing-history")).toHaveTextContent("streams/carla.jsonl");
    // Both approvals sit under the record they act on.
    const record = screen.getAllByTestId("record").find((node) => node.dataset.target === "punch-list.md#4");
    expect(record?.querySelectorAll("[data-testid='attested-action']")).toHaveLength(2);
  });

  it("inspects a claim in the person's name and disputes it with their header, keeping the original", async () => {
    const claim = actionOf("a1", "unknown", {}, { actor: "ana", keyId: "k-stranger" });
    actions = [claim];
    alerts = [claim];
    open();
    const alertsPart = await screen.findByTestId("alerts");
    const card = await cardOf("a1", alertsPart);
    await userEvent.click(within(card).getByRole("button", { name: "Inspect" }));
    expect(JSON.parse(within(card).getByTestId("payload").textContent)).toEqual(claim.payload);

    await userEvent.click(within(card).getByRole("button", { name: "Dispute “item.approve: approved”" }));
    const form = await screen.findByTestId("dispute-form");
    const send = within(form).getByRole("button", { name: "Record the dispute" });
    await userEvent.click(send);
    expect(await within(form).findByText("Say why you dispute it.")).toBeInTheDocument();
    expect(sent).toEqual([]);
    await userEvent.type(within(form).getByRole("textbox", { name: /Reason/ }), "  I did not approve this  ");
    await userEvent.click(send);
    await waitFor(() => { expect(sent).toHaveLength(1); });
    expect(sent[0]).toMatchObject({ url: path(ATTESTATION_PATHS.dispute), method: "POST", body: { actionId: "a1", reason: "I did not approve this" } });
    expect(sent[0]?.headers.get(PERSON_CLICK_HEADER)).toBe("1");
    // The original is still listed, now disputed, and no longer an open alert.
    await waitFor(async () => { expect(await cardOf("a1")).toHaveAttribute("data-verification", "disputed"); });
    await waitFor(() => { expect(screen.getByTestId("alerts")).toHaveTextContent("Nothing in your name fails to verify."); });
  });

  it("registers, rotates and revokes keys only from the person's click, each with their header", async () => {
    keys = [keyOf("k1", { trustedByMe: true, here: true })];
    open();
    await userEvent.click(await screen.findByRole("button", { name: "Register this device's key" }));
    let form = await screen.findByTestId("key-form");
    await userEvent.type(within(form).getByRole("textbox", { name: /Name for this device/ }), "work laptop");
    await userEvent.click(within(form).getByRole("button", { name: "Register" }));
    await waitFor(() => { expect(keyChanges()).toHaveLength(1); });

    await userEvent.click(within(await keyCardOf("k1")).getByRole("button", { name: "Rotate the key “laptop”" }));
    form = await screen.findByTestId("key-form");
    await userEvent.click(within(form).getByRole("button", { name: "Rotate" }));
    await waitFor(() => { expect(keyChanges()).toHaveLength(2); });

    await userEvent.click(within(await keyCardOf("k1")).getByRole("button", { name: "Revoke the key “laptop”" }));
    form = await screen.findByTestId("key-form");
    await userEvent.click(within(form).getByRole("button", { name: "Revoke" }));
    await waitFor(() => { expect(keyChanges()).toHaveLength(3); });

    await userEvent.click(within(await keyCardOf("k1")).getByRole("button", { name: "Revoke the key “laptop”" }));
    form = await screen.findByTestId("key-form");
    const since = within(form).getByLabelText(/Uncertain since/);
    await userEvent.type(since, "2100-01-01T08:30");
    await userEvent.click(within(form).getByRole("button", { name: "Revoke" }));
    expect(await within(form).findByText(/That time has not come yet/)).toBeInTheDocument();
    expect(keyChanges()).toHaveLength(3);
    await userEvent.clear(since);
    await userEvent.type(since, "2026-12-10T08:30");
    await userEvent.click(within(form).getByRole("button", { name: "Revoke" }));
    await waitFor(() => { expect(keyChanges()).toHaveLength(4); });

    expect(keyChanges()).toEqual([
      { op: "register", label: "work laptop" },
      { op: "rotate", keyId: "k1" },
      { op: "revoke", keyId: "k1" },
      { op: "revoke", keyId: "k1", uncertainSince: new Date("2026-12-10T08:30").toISOString() },
    ]);
    for (const request of sent) expect(request.headers.get(PERSON_CLICK_HEADER)).toBe("1");
  });

  it("says what signing is for and offers the first key while nothing is signed", async () => {
    open();
    await userEvent.click(await screen.findByRole("button", { name: "Register this device's key" }));
    const form = await screen.findByTestId("key-form");
    expect(form).toHaveAttribute("data-op", "register");
    expect(screen.queryByTestId("alerts")).toBeNull();
    expect(screen.queryByRole("button", { name: "Grant an agent a key" })).toBeNull();
    // Nobody is named yet, so the first key needs the person's name.
    await userEvent.type(within(form).getByRole("textbox", { name: /Name for this device/ }), "laptop");
    await userEvent.click(within(form).getByRole("button", { name: "Register" }));
    expect(await within(form).findByText("Write your name.")).toBeInTheDocument();
    expect(sent).toEqual([]);
    await userEvent.type(within(form).getByRole("textbox", { name: /Your name/ }), "Sam");
    await userEvent.click(within(form).getByRole("button", { name: "Register" }));
    await waitFor(() => { expect(keyChanges()).toEqual([{ op: "register", label: "laptop", person: "Sam" }]); });
  });

  it("offers rotate and revoke only on the person's own keys, and says when trust reaches a key through another", async () => {
    keys = [keyOf("k1", { trustedByMe: true, trusted: true, here: true }), keyOf("k2", { person: "bo", mine: false, trusted: true })];
    open();
    const own = within(await keyCardOf("k1"));
    expect(own.getByRole("button", { name: "Rotate the key “laptop”" })).toBeInTheDocument();
    expect(own.getByRole("button", { name: "Revoke the key “laptop”" })).toBeInTheDocument();
    const theirs = within(await keyCardOf("k2"));
    expect(theirs.queryByRole("button", { name: "Rotate the key “laptop”" })).toBeNull();
    expect(theirs.queryByRole("button", { name: "Revoke the key “laptop”" })).toBeNull();
    expect(theirs.getByText("Trusted through a key you trust")).toBeInTheDocument();
  });

  it("says since when a teammate's first key is known and who brought it, and marks a second key nobody vouched for as new", async () => {
    keys = [
      keyOf("k1", { person: "bo", mine: false, trusted: true, firstSeen: true, knownSince: "2026-12-03T10:00:00Z", broughtBy: "Bo" }),
      keyOf("k2", { person: "bo", mine: false, trusted: false }),
      keyOf("k3", { person: "cy", mine: false, trusted: false }),
    ];
    open();
    const first = await keyCardOf("k1");
    expect(first).toHaveTextContent(/Known since .*2026/);
    expect(first).toHaveTextContent("Git by Bo");
    expect(within(await keyCardOf("k2")).getByRole("note")).toHaveTextContent("bo");
    // Nobody of that name is known yet, so nothing says that it is new beside another.
    expect(within(await keyCardOf("k3")).queryByRole("note")).toBeNull();
  });

  it("shows the person's own first key by its device's name, with no comparison they never made", async () => {
    keys = [keyOf("k1", { label: "Study laptop", here: true, authorizedBy: null, trustedByMe: true, trusted: true }), keyOf("k2", { label: "Old laptop", authorizedBy: null })];
    open();
    const first = within(await keyCardOf("k1"));
    expect(first.getByText("Study laptop")).toBeInTheDocument();
    expect(first.getByText("Made on this device")).toBeInTheDocument();
    expect(first.queryByText("You compared this fingerprint")).toBeNull();
    expect(first.queryByTestId("authorized-by")).toBeNull();
    // A key made elsewhere under the person's own name still says that nobody vouched for it.
    expect(within(await keyCardOf("k2")).getByTestId("authorized-by")).toHaveTextContent("No trusted key authorized it");
  });

  it("tells a signature apart from the authority behind it, and flags a required action that does not verify", async () => {
    actions = [
      actionOf("a1", "verified", { authority: { held: false, reason: "the grant ended" } }),
      actionOf("a2", "unsigned", { required: true }),
    ];
    open();
    expect(await screen.findByTestId("authority-not-held")).toHaveTextContent("the grant ended");
    expect(screen.getByTestId("required-unverified")).toBeInTheDocument();
  });

  it("trusts a fingerprint only once the one read on the device matches, case and all", async () => {
    keys = [keyOf("k1", { fingerprint: "SHA256:AbCd1234", trustedByMe: false })];
    open();
    await userEvent.click(within(await keyCardOf("k1")).getByRole("button", { name: "Compare and trust the key “laptop”" }));
    const form = await screen.findByTestId("key-form");
    const typed = within(form).getByRole("textbox", { name: /As read on the device/ });
    const trust = within(form).getByRole("button", { name: "Trust this key" });
    await userEvent.type(typed, "SHA256:abcd1234");
    expect(within(form).getByTestId("fingerprint-match")).toHaveAttribute("data-matches", "false");
    expect(trust).toBeDisabled();
    await userEvent.clear(typed);
    await userEvent.type(typed, "SHA256: AbCd 1234");
    expect(within(form).getByTestId("fingerprint-match")).toHaveAttribute("data-matches", "true");
    await userEvent.click(trust);
    await waitFor(() => { expect(keyChanges()).toEqual([{ op: "trust", keyId: "k1", fingerprint: "SHA256:AbCd1234" }]); });
    expect(sent[0]?.headers.get(PERSON_CLICK_HEADER)).toBe("1");
  });

  it("offers rotating a key only on the device that holds it, and granting one only from a device with a trusted key", async () => {
    keys = [keyOf("k1", { trustedByMe: true, trusted: true })];
    open();
    const card = within(await keyCardOf("k1"));
    expect(card.queryByRole("button", { name: /Rotate/ })).toBeNull();
    expect(card.getByText(/Rotate it on that one/)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Grant an agent a key" })).toBeDisabled();
    expect(screen.getByText(/this device needs a trusted key of its own/)).toBeInTheDocument();
  });

  it("grants an agent's conversation a key for the names it signs under: Nightshift's, the rules' and one the person writes", async () => {
    actions = [actionOf("a1", "verified")];
    keys = [keyOf("k1", { trustedByMe: true, trusted: true, here: true })];
    required = ["release.cut"];
    open();
    await cardOf("a1");
    await userEvent.click(await screen.findByRole("button", { name: "Grant an agent a key" }));
    const form = await screen.findByTestId("key-form");
    const grant = within(form).getByRole("button", { name: "Grant" });
    await userEvent.click(within(form).getByLabelText(/Agent's conversation/, { selector: "input" }));
    await userEvent.click(await within(form).findByRole("option", { name: "Release helper" }));
    await userEvent.click(grant);
    expect(await within(form).findByText("Choose at least one action.")).toBeInTheDocument();
    await userEvent.click(within(form).getByLabelText(/Actions it may sign/, { selector: "input" }));
    await userEvent.click(await within(form).findByRole("option", { name: "Approve a plan" }));
    await userEvent.click(await within(form).findByRole("option", { name: "release.cut" }));
    // A name nobody signs under is not taken for a new one: that is a choice of its own.
    await userEvent.type(within(form).getByLabelText(/Actions it may sign/, { selector: "input" }), "docs.publish");
    expect(within(form).queryByRole("option", { name: /docs\.publish/ })).toBeNull();
    await userEvent.clear(within(form).getByLabelText(/Actions it may sign/, { selector: "input" }));
    await userEvent.click(await within(form).findByRole("option", { name: "Another name…" }));
    await userEvent.click(grant);
    expect(await within(form).findByText(/^Write the name/)).toBeInTheDocument();
    expect(sent).toEqual([]);
    await userEvent.type(within(form).getByRole("textbox", { name: /The other name/ }), "docs.publish");
    const until = within(form).getByLabelText("Until");
    halfType(until);
    await userEvent.click(grant);
    expect(await within(form).findByText(/The date and time are not complete/)).toBeInTheDocument();
    expect(sent).toEqual([]);
    Reflect.deleteProperty(until, "validity");
    await userEvent.click(grant);
    await waitFor(() => { expect(keyChanges()).toEqual([{ op: "grant", agentSession: "s1", actions: ["plan.approved", "release.cut", "docs.publish"], until: null }]); });
    expect(sent[0]?.headers.get(PERSON_CLICK_HEADER)).toBe("1");
  });

  it("offers agents reads and disputes but no key change, and an agent's dispute never carries the person's header", async () => {
    actions = [actionOf("a1", "verified")];
    keys = [keyOf("k1")];
    const catalog = open();
    await cardOf("a1");
    await waitFor(() => { expect(catalog.list().map((entry) => entry.key)).toContain("attestation.dispute"); });
    const attestationKeys = catalog.list().map((entry) => entry.key).filter((key) => key.startsWith("attestation."));
    expect(attestationKeys.sort()).toEqual(["attestation.alerts", "attestation.dispute", "attestation.inspect", "attestation.keys", "attestation.list"]);

    const agent = { onBehalf: { requester: REQUESTER, representative: null, delegation: null, agent: { sessionId: "s1", host: "claude", model: null } }, projectId: PROJECT };
    expect(await catalog.execute({ key: "attestation.inspect", args: { actionId: "a1" }, idempotencyKey: "inspect-1" }, agent)).toMatchObject({ status: "executed", result: { payload: { actionId: "a1" } } });
    expect(await catalog.execute({ key: "attestation.keys", args: {}, idempotencyKey: "keys-1" }, agent)).toMatchObject({ status: "executed", result: { keys: [{ keyId: "k1" }] } });

    const held = await catalog.execute({ key: "attestation.dispute", args: { actionId: "a1", reason: "wrong revision" }, idempotencyKey: "dispute-1" }, agent);
    expect(held).toMatchObject({ status: "awaiting-approval" });
    expect(sent).toEqual([]);
    expect(await catalog.decide("dispute-1", true)).toMatchObject({ status: "executed" });
    expect(sent).toHaveLength(1);
    expect(sent[0]).toMatchObject({ url: path(ATTESTATION_PATHS.dispute), body: { actionId: "a1", reason: "wrong revision" } });
    expect(sent[0]?.headers.get(PERSON_CLICK_HEADER)).toBeNull();
  });
});
