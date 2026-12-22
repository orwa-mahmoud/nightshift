import type { ActionCall } from "@contracts/catalog";
import { ACTION_KINDS, APPROVAL_MODES, NO_ARGUMENTS } from "@contracts/catalog";
import type { Authority, AuthorityAnswer, AuthorityRequest } from "@contracts/delegation";
import { AUTHORITY, REQUESTER } from "@contracts/delegation";
import { describe, expect, it, vi } from "vitest";
import { ActionCatalog, type CallOrigin } from "./catalog";

const ANA: CallOrigin = {
  onBehalf: { requester: REQUESTER, representative: "ana", delegation: null, agent: { sessionId: "s1", host: "claude", model: "opus" } },
  projectId: "p1",
};

const START = "assistant.shift.start";

/** Answers every call with whatever `decide` says now, and counts how often it was asked. */
const authorityOf = (decide: (request: AuthorityRequest) => Authority) => {
  const asked: AuthorityRequest[] = [];
  const check = vi.fn((request: AuthorityRequest): Promise<AuthorityAnswer> => {
    asked.push(request);
    return Promise.resolve({ authority: decide(request), delegation: "d1", reason: "decided by the test" });
  });
  return { check, asked };
};

/** A write action whose runs can be held open until the test releases them. */
const startAction = (catalog: ActionCatalog) => {
  const releases: (() => void)[] = [];
  const run = vi.fn(
    (_args: Readonly<Record<string, unknown>>, signal: AbortSignal) =>
      new Promise<{ shiftId: string }>((resolve, reject) => {
        signal.addEventListener("abort", () => { reject(new Error("aborted")); });
        releases.push(() => { resolve({ shiftId: `run-${String(releases.length)}` }); });
      }),
  );
  catalog.register({
    descriptor: {
      key: START,
      kind: ACTION_KINDS.write,
      description: "Start a shift.",
      arguments: { type: "object", properties: { projectId: { type: "string", description: "The project." } }, required: ["projectId"], additionalProperties: false },
      projectArgument: "projectId",
    },
    run,
  });
  return { run, release: (index: number) => { releases[index]?.(); }, started: () => releases.length };
};

const call = (idempotencyKey: string): ActionCall => ({ key: START, args: { projectId: "p1" }, idempotencyKey });

const settle = async (until: () => boolean): Promise<void> => {
  await vi.waitFor(() => { expect(until()).toBe(true); });
};

describe("an agent's call under the person's delegations", () => {
  it("never runs a write at the read or draft level; a draft runs only when the person sends it", async () => {
    const catalog = new ActionCatalog();
    let level: Authority = AUTHORITY.refuse;
    const authority = authorityOf(() => level);
    catalog.setAuthority(authority.check);
    const start = startAction(catalog);

    const refused = await catalog.execute(call("read-1"), ANA);
    expect(refused).toMatchObject({ status: "rejected", reason: "not-available", detail: "decided by the test" });

    level = AUTHORITY.draft;
    const drafted = await catalog.execute(call("draft-1"), ANA);
    expect(drafted.status).toBe("awaiting-approval");
    expect(catalog.pending()).toEqual([expect.objectContaining({ mode: APPROVAL_MODES.draft, origin: ANA })]);
    expect(start.run).not.toHaveBeenCalled();
    expect(authority.asked[0]).toEqual({ representative: "ana", action: START, projectId: "p1", sessionId: null, conversation: ANA.onBehalf.agent?.sessionId });

    const sending = catalog.decide("draft-1", true);
    await settle(() => start.started() === 1);
    start.release(0);
    expect((await sending).status).toBe("executed");
    expect(start.run).toHaveBeenCalledTimes(1);
  });

  it("runs a delegated launch once when its acknowledgement is lost and the same key comes again", async () => {
    const catalog = new ActionCatalog();
    catalog.setAuthority(authorityOf(() => AUTHORITY.run).check);
    const start = startAction(catalog);

    const first = catalog.execute(call("launch-1"), ANA);
    const retriedWhileRunning = catalog.execute(call("launch-1"), ANA);
    await settle(() => start.started() === 1);
    start.release(0);
    const receipt = await first;
    expect(receipt.status).toBe("executed");
    expect(await retriedWhileRunning).toBe(receipt);
    // The answer never reached the agent, which sends the same call again later.
    expect(await catalog.execute(call("launch-1"), ANA)).toBe(receipt);
    expect(start.run).toHaveBeenCalledTimes(1);
  });

  it("asks the person about a start that waited its turn while its delegation was revoked", async () => {
    const catalog = new ActionCatalog();
    let revoked = false;
    const authority = authorityOf(() => (revoked ? AUTHORITY.ask : AUTHORITY.run));
    catalog.setAuthority(authority.check);
    const start = startAction(catalog);

    const running = catalog.execute(call("start-a"), ANA);
    const queued = catalog.execute(call("start-b"), ANA);
    await settle(() => start.started() === 1);
    expect(catalog.history().find((record) => record.idempotencyKey === "start-b")?.state).toBe("queued");

    revoked = true;
    start.release(0);
    expect((await running).status).toBe("executed");
    expect((await queued).status).toBe("awaiting-approval");
    expect(catalog.pending().map((entry) => entry.call.idempotencyKey)).toEqual(["start-b"]);
    expect(start.run).toHaveBeenCalledTimes(1);
    expect(authority.check).toHaveBeenCalledTimes(2);
  });

  it("puts a held call to the delegations again at the moment the person approves it", async () => {
    const catalog = new ActionCatalog();
    let answer: Authority = AUTHORITY.ask;
    catalog.setAuthority(authorityOf(() => answer).check);
    const start = startAction(catalog);

    expect((await catalog.execute(call("held-1"), ANA)).status).toBe("awaiting-approval");
    answer = AUTHORITY.refuse;
    expect(await catalog.decide("held-1", true)).toMatchObject({ status: "rejected", reason: "not-available" });
    expect(start.run).not.toHaveBeenCalled();
  });

  it("weighs a change to an open record in that record's project, not in the conversation's", async () => {
    const catalog = new ActionCatalog();
    const authority = authorityOf((request) => (request.projectId === "p1" ? AUTHORITY.run : AUTHORITY.ask));
    catalog.setAuthority(authority.check);
    const run = vi.fn();
    catalog.register({ descriptor: { key: "council.stop", kind: ACTION_KINDS.write, description: "Stop the round.", on: { projectId: "p2", councilId: "c1" }, arguments: NO_ARGUMENTS }, run });

    expect((await catalog.execute({ key: "council.stop", args: {}, idempotencyKey: "stop-1" }, ANA)).status).toBe("awaiting-approval");
    expect(authority.asked[0]?.projectId).toBe("p2");
    expect(run).not.toHaveBeenCalled();
  });

  it("lets the person take over a delegated action while it runs, and keeps who stood behind it", async () => {
    const catalog = new ActionCatalog();
    catalog.setAuthority(authorityOf(() => AUTHORITY.run).check);
    const start = startAction(catalog);

    const running = catalog.execute(call("long-1"), ANA);
    await settle(() => start.started() === 1);
    expect(catalog.takeOver("long-1")).toMatchObject({ status: "rejected", reason: "declined-by-person" });
    expect(await running).toMatchObject({ status: "rejected", reason: "declined-by-person" });
    const [record] = catalog.history();
    expect(record).toMatchObject({ key: START, state: "answered", onBehalf: { requester: REQUESTER, representative: "ana", delegation: "d1", agent: { sessionId: "s1" } } });
  });

  it("refuses an action only the person may take when an agent calls it, and runs it from their click", async () => {
    const catalog = new ActionCatalog();
    const authority = authorityOf(() => AUTHORITY.run);
    catalog.setAuthority(authority.check);
    const grant = vi.fn(() => "granted");
    catalog.register({ descriptor: { key: "delegation.grant", kind: ACTION_KINDS.write, description: "Grant.", arguments: NO_ARGUMENTS }, personOnly: true, run: grant });

    expect(await catalog.execute({ key: "delegation.grant", args: {}, idempotencyKey: "agent-grant" }, ANA)).toMatchObject({ status: "rejected", reason: "not-available" });
    expect(await catalog.execute({ key: "delegation.grant", args: {}, idempotencyKey: "outside-grant" })).toMatchObject({ status: "rejected" });
    expect(grant).not.toHaveBeenCalled();
    expect(authority.check).not.toHaveBeenCalled();

    expect(await catalog.execute({ key: "delegation.grant", args: {}, idempotencyKey: "click-grant", byPerson: true })).toMatchObject({ status: "executed", result: "granted" });
  });
});
