import { mkdir, readFile, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { AUTH, ERROR_CODES, HTTP_STATUS } from "../contracts/api.js";
import type { AlertsResponse, KeysResponse, VerifiedAction, VerifyResponse } from "../contracts/attestation.js";
import { ATTESTATION_PATHS, VERIFICATIONS } from "../contracts/attestation.js";
import { PERSON_CLICK_HEADER } from "../contracts/delegation.js";
import { nsChildEnv, nsExit, pluginRoot, projectIdOf, removeFolder, startServer, systemPath, temporaryFolder, type RunningServer } from "./support/server.js";
import { writeList } from "./support/lists.js";

const PLAN = "# Punch List — night\n\n## Shift contract\n\nWork it.\n\n## Items\n\n- [ ] **1. One.** <!-- id: aa01 -->\n- [ ] **2. Two.** <!-- id: aa02 -->\n";

/** What a browser adds to a request from the app's own page, and the person's own click. */
const FROM_THE_APP = { "sec-fetch-site": "same-origin" } as const;
const BY_PERSON = { [PERSON_CLICK_HEADER]: "1", ...FROM_THE_APP } as const;

/** A claim in Alice's name, signed by a key no roster holds. */
const impersonation = (workspace: string): string =>
  JSON.stringify({
    id: "claimed",
    at: 1,
    kind: "action",
    data: {
      payload: { v: 1, action: "item.approve", actionId: "claimed", workspace, targets: ["item:aa02"], revision: "x", outcome: "approved", at: "2026-01-01T00:00:00Z", actor: "alice", role: "approved", character: null, delegation: null, agent: null, keyId: "k0000000000000000" },
      signature: "-----BEGIN SSH SIGNATURE-----\nAAAA\n-----END SSH SIGNATURE-----\n",
    },
  });

describe("attributed actions over HTTP", () => {
  let root: string;
  let project: string;
  let config: string;
  let app: RunningServer;
  let id: string;

  const send = (path: string, method = "GET", body?: unknown, extra: Record<string, string> = {}) =>
    fetch(`${app.url}${path}`, { method, headers: { [AUTH.headerName]: app.key, "content-type": "application/json", ...extra }, ...(body === undefined ? {} : { body: JSON.stringify(body) }) });
  const at = (path: string): string => path.replace(":projectId", id);
  const verified = async (): Promise<VerifyResponse> => (await (await send(at(ATTESTATION_PATHS.verify))).json()) as VerifyResponse;
  const keys = async (): Promise<KeysResponse> => (await (await send(at(ATTESTATION_PATHS.keys))).json()) as KeysResponse;
  const change = (body: unknown, headers: Record<string, string> = BY_PERSON) => send(at(ATTESTATION_PATHS.keyChange), "POST", body, headers);
  const env = (): Record<string, string> => ({ ...nsChildEnv(), HOME: root, XDG_CONFIG_HOME: config, NIGHTSHIFT_KEYCHAIN: "memory", NIGHTSHIFT_PLUGIN_ROOT: pluginRoot });
  const cli = (args: readonly string[]) => nsExit(args, { cwd: project, env: env() });
  const byId = (all: readonly VerifiedAction[]) => Object.fromEntries(all.map((a) => [a.payload.actionId, a.verification]));

  beforeEach(async () => {
    root = await temporaryFolder("nightshift-attestation-");
    project = join(root, "proj");
    const state = join(project, ".nightshift");
    await mkdir(join(state, "plans/night"), { recursive: true });
    await writeFile(join(state, "state-version"), "5\n");
    await writeFile(join(state, "rules.json"), await readFile(join(pluginRoot, "config/nightshift-rules-template.json")));
    await writeList(join(state, "plans/night"), PLAN);
    await mkdir(join(state, "shifts/night"), { recursive: true });
    await writeList(join(state, "shifts/night"), PLAN);
    config = join(root, "config");
    await mkdir(join(config, "nightshift"), { recursive: true });
    await writeFile(join(config, "nightshift", "projects.md"), `${project}\n`);
    id = projectIdOf(project);
    app = await startServer({ HOME: root, XDG_CONFIG_HOME: config, NIGHTSHIFT_PLUGIN_ROOT: pluginRoot, NIGHTSHIFT_KEYCHAIN: "memory", PATH: systemPath });
  });

  afterEach(async () => {
    await app.close();
    await removeFolder(root);
  });

  it("lets a conversation's agent sign what any of its grants from the app covers, and nothing else", async () => {
    await change({ op: "register", label: "laptop", person: "alice" });
    const grant = (actions: readonly string[]) => change({ op: "grant", agentSession: "chat-1", actions, until: null });
    const sign = (action: string) =>
      nsExit(["sign", "--action", action, "--target", "plan:night", "--outcome", "done", "--shift", "night"], { cwd: project, env: { ...env(), NIGHTSHIFT_CHAT: "chat-1" } });

    const ungranted = await sign("plan.approved");
    expect(ungranted.code).toBe(2);
    expect(ungranted.stderr).toContain("chat-1");

    for (const action of ["plan.proposed", "plan.approved", "plan.started"]) expect((await grant([action])).status).toBe(HTTP_STATUS.ok);
    const [first] = (await keys()).keys.filter((k) => k.grant?.actions.includes("plan.proposed"));
    expect((await change({ op: "revoke", keyId: first?.keyId })).status).toBe(HTTP_STATUS.ok);

    for (const action of ["plan.approved", "plan.started"]) {
      const signed = await sign(action);
      expect(signed.code, signed.stderr).toBe(0);
    }
    for (const action of ["plan.proposed", "plan.reviewed"]) expect((await sign(action)).code).toBe(2);
    const signed = (await verified()).actions.filter((a) => a.payload.agent?.sessionId === "chat-1");
    expect(signed.map((a) => [a.payload.action, a.verification, a.authority?.held]).sort()).toEqual([["plan.approved", "verified", true], ["plan.started", "verified", true]]);
  });

  it("signs with the grant whose delegation the action names", async () => {
    await change({ op: "register", label: "laptop", person: "alice" });
    for (const delegation of [{ delegation: "d1" }, {}]) {
      expect((await change({ op: "grant", agentSession: "s1", actions: ["item.execute"], until: null, ...delegation })).status).toBe(HTTP_STATUS.ok);
    }
    const sign = (id: string, ...delegation: readonly string[]) => cli(["sign", "--agent-session", "s1", "--action", "item.execute", "--action-id", id, "--target", "item:aa01", "--outcome", "done", ...delegation]);
    for (const signed of [await sign("plain"), await sign("delegated", "--delegation", "d1")]) expect(signed.code, signed.stderr).toBe(0);
    const made = (await verified()).actions.filter((a) => a.payload.agent?.sessionId === "s1");
    expect(made.map((a) => [a.payload.actionId, a.authority?.held]).sort()).toEqual([["delegated", true], ["plain", true]]);
  });

  it("changes keys only on the person's own click, and the screens, the command line and the alerts agree", async () => {
    for (const headers of [{}, { [PERSON_CLICK_HEADER]: "1" }, FROM_THE_APP]) {
      const refused = await change({ op: "register", label: "laptop", person: "alice" }, headers);
      expect(refused.status).toBe(HTTP_STATUS.forbidden);
      expect(((await refused.json()) as { error: string }).error).toBe(ERROR_CODES.forbiddenOrigin);
    }
    expect(await keys()).toEqual({ person: null, keys: [] });

    expect((await change({ op: "register", label: "laptop", person: "alice" })).status).toBe(HTTP_STATUS.ok);
    const { person, keys: [laptop] } = await keys();
    expect(person).toBe("alice");
    expect(laptop).toMatchObject({ person: "alice", kind: "device", mine: true, trusted: true, trustedByMe: true, revokedAt: null, authorizedBy: null });
    expect(laptop?.fingerprint).toMatch(/^SHA256:/);

    // A grant is always scoped; a scoped one gives the agent its own key.
    expect((await change({ op: "grant", agentSession: "s1", actions: [], until: null })).status).toBe(HTTP_STATUS.badRequest);
    expect((await change({ op: "grant", agentSession: "s1", actions: ["item.execute"], until: null })).status).toBe(HTTP_STATUS.ok);
    const agentKey = (await keys()).keys.find((k) => k.kind === "agent");
    expect(agentKey).toMatchObject({ person: "alice", trusted: true, grant: { actions: ["item.execute"], until: null } });

    // The agent signs as itself on the command line; a person's key never signs without them.
    const signed = await cli(["sign", "--agent-session", "s1", "--host", "claude", "--action", "item.execute", "--target", "item:aa01", "--outcome", "done"]);
    expect(signed.code, signed.stderr).toBe(0);
    const agentAction = /^recorded\t(\S+)\tsigned\t/m.exec(signed.stdout)?.[1];
    expect(agentAction).toBeDefined();
    const asPerson = await cli(["sign", "--action", "item.approve", "--target", "item:aa01", "--outcome", "approved"]);
    expect(asPerson.code).toBe(2);
    expect(asPerson.stderr).toContain("person present");

    // An unsigned legacy record line, and a claim in Alice's name under a key nobody holds.
    const state = join(project, ".nightshift");
    await writeFile(join(state, "plans/night/plan-record.md"), "# Record — night\n\n- approved · dave · 2026-01-01 09:00 · revision 1.2.3\n");
    const workspace = (await verified()).actions.find((a) => a.payload.actionId === agentAction)?.payload.workspace ?? "";
    await writeFile(join(state, "events/forged.jsonl"), `${impersonation(workspace)}\n`);

    const report = await verified();
    expect(report.incomplete).toBe(true);
    expect(report.actions.every((a) => (VERIFICATIONS as readonly string[]).includes(a.verification))).toBe(true);
    const agentCheck = report.actions.find((a) => a.payload.actionId === agentAction);
    expect(agentCheck).toMatchObject({ verification: "verified", authority: { held: true }, required: false, payload: { actor: "alice", agent: { sessionId: "s1", host: "claude" } } });
    expect(report.actions.find((a) => a.payload.actor === "dave")?.verification).toBe("unsigned");
    expect(byId(report.actions).claimed).toBe("unknown");
    const fromCli = await cli(["verify", "--json"]);
    expect(fromCli.code).toBe(0);
    expect(byId((JSON.parse(fromCli.stdout) as VerifyResponse).actions)).toEqual(byId(report.actions));

    const alerts = (await (await send(at(ATTESTATION_PATHS.alerts))).json()) as AlertsResponse;
    expect(alerts.actions.map((a) => a.payload.actionId)).toEqual(["claimed"]);

    // Alice disputes the claim with her own click; the claim stays, disputed.
    expect((await send(at(ATTESTATION_PATHS.dispute), "POST", { actionId: "claimed", reason: "not mine" }, FROM_THE_APP)).status).toBe(HTTP_STATUS.forbidden);
    const disputed = await send(at(ATTESTATION_PATHS.dispute), "POST", { actionId: "claimed", reason: "not mine" }, BY_PERSON);
    expect(disputed.status).toBe(HTTP_STATUS.ok);
    const after = (await disputed.json()) as VerifyResponse;
    expect(byId(after.actions).claimed).toBe("disputed");
    expect(after.actions.find((a) => a.payload.action === "action.dispute")).toMatchObject({ verification: "verified", payload: { actor: "alice", targets: ["action:claimed"] } });
    expect(await readFile(join(state, "events/forged.jsonl"), "utf8")).toBe(`${impersonation(workspace)}\n`);

    // The rules require item.approve signed: the screen still reads, the claim is marked, the command line exits 3.
    const rules = JSON.parse(await readFile(join(state, "rules.json"), "utf8")) as Record<string, unknown>;
    await writeFile(join(state, "rules.json"), JSON.stringify({ ...rules, signing: { require: ["item.approve"], warn: false } }));
    const enforced = await verified();
    expect(enforced.actions.find((a) => a.payload.actionId === "claimed")).toMatchObject({ required: true });
    expect((await cli(["verify"])).code).toBe(3);

    // Rotating the laptop's key revokes it in favour of the new one.
    expect((await change({ op: "rotate", keyId: laptop?.keyId })).status).toBe(HTTP_STATUS.ok);
    const rotated = (await keys()).keys.find((k) => k.keyId === laptop?.keyId);
    expect(rotated?.revokedAt).toEqual(expect.any(String));
    expect(rotated?.replacedBy).toEqual(expect.any(String));
    expect((await keys()).keys.find((k) => k.keyId === rotated?.replacedBy)).toMatchObject({ trusted: true, mine: true, revokedAt: null });

    expect((await send("/api/projects/nobody/attestation")).status).toBe(HTTP_STATUS.notFound);
  });
});
