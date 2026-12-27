import { spawn } from "node:child_process";
import { mkdir, readFile, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { AUTH, HTTP_STATUS } from "../contracts/api.js";
import type { ChatSessionSummary, SessionDetail } from "../contracts/chat.js";
import { CHAT_PATHS } from "../contracts/chat.js";
import { PERSON_CLICK_HEADER } from "../contracts/delegation.js";
import type { ShiftActionReceipt, ShiftDetail } from "../contracts/shifts.js";
import { SHIFT_ERROR_CODES, SHIFT_OUTCOMES, SHIFT_PATHS } from "../contracts/shifts.js";
import { coreBinary, fakeAgentPath, personEnv, pluginRoot, projectIdOf, registerProjects, removeFolder, startServer, temporaryFolder, type RunningServer } from "./support/server.js";
import { writeList } from "./support/lists.js";

const HOUR_S = 3600;
const DAEMONS = { rule: "elevation.daemons.policy", value: "allow", scope: "shift" };

/** The question the guard gives an agent for `DAEMONS`, word for word. */
const DAEMONS_QUESTION =
  'Allow daemons until the shift night ends? The agents could then run such commands without being stopped. (elevation.daemons.policy: "deny" → "allow") Answer "yes" or "no".';
const reply = (text: string) => [
  { type: "system", subtype: "init", session_id: "host-1" },
  { type: "assistant", message: { content: [{ type: "text", text }] } },
  { type: "result", subtype: "success", is_error: false, result: "" },
];

describe("changing a running shift from the app", () => {
  let root: string;
  let project: string;
  let app: RunningServer;
  let ends: number;
  const byPerson = { [PERSON_CLICK_HEADER]: "1", "sec-fetch-site": "same-origin" };
  const at = (path: string, changeId = "") => `${app.url}${path.replace(":projectId", projectIdOf(project)).replace(":shiftId", "night").replace(":changeId", changeId)}`;
  const send = (url: string, body: unknown, extra: Record<string, string> = {}) =>
    fetch(url, { method: "POST", headers: { [AUTH.headerName]: app.key, "content-type": "application/json", ...extra }, body: JSON.stringify(body) });
  const shift = async () => (await (await fetch(at(SHIFT_PATHS.shift), { headers: { [AUTH.headerName]: app.key } })).json()) as ShiftDetail;
  const file = (path: string) => join(project, ".nightshift", "shifts", "night", path);
  const deadline = async () => Number(await readFile(file("runtime/deadline"), "utf8"));

  beforeEach(async () => {
    root = await temporaryFolder("nightshift-changes-");
    project = join(root, "harbor");
    ends = Math.floor(Date.now() / 1000) + HOUR_S;
    await mkdir(file("runtime"), { recursive: true });
    await writeFile(join(project, ".nightshift", "state-version"), "5\n");
    await writeFile(join(project, ".nightshift", "rules.json"), '{"elevation": {"daemons": {"policy": "deny"}}}\n');
    await writeList(file("."), "# Punch List — night\n\n## Items\n\n- [ ] **1. One.** <!-- id: aa11 -->\n");
    await writeFile(file("runtime/.shift-armed"), "");
    await writeFile(file("runtime/deadline"), `${String(ends)}\n`);
    const config = await registerProjects(root, [project]);
    const script = join(root, "script.json");
    await writeFile(script, JSON.stringify([reply("I will look."), reply("Tests pass. Go on?"), reply(`Nothing yet. ${DAEMONS_QUESTION}`), reply("Done.")]));
    app = await startServer({ HOME: root, XDG_CONFIG_HOME: config, NIGHTSHIFT_PLUGIN_ROOT: pluginRoot, NIGHTSHIFT_FAKE_AGENT_SCRIPT: script, ...(await fakeAgentPath(join(root, "bin"), "claude", join(root, "args.json"))) });
  });

  afterEach(async () => {
    await app.close();
    await removeFolder(root);
  });

  /** The guard's answer to the agent of the conversation `id` asking to allow daemons: why not, or nothing. */
  const guarded = (id: string) =>
    new Promise<string>((resolve, reject) => {
      const env = personEnv({ HOME: root, PATH: process.env.PATH ?? "", NIGHTSHIFT_CHAT: id, CLAUDE_PROJECT_DIR: project, NIGHTSHIFT_PLUGIN_ROOT: pluginRoot });
      const guard = spawn(coreBinary(), ["hook", "claude", "hardhat"], { cwd: project, env });
      let said = "";
      guard.stdout.on("data", (text: Buffer) => { said += text.toString(); });
      guard.once("error", reject);
      guard.once("close", () => {
        const answer = said === "" ? {} : (JSON.parse(said) as { hookSpecificOutput?: { permissionDecisionReason?: string } });
        resolve(answer.hookSpecificOutput?.permissionDecisionReason ?? "");
      });
      const command = `"${join(pluginRoot, "runtime", "ns")}" set-rule ${DAEMONS.rule} allow --scope shift --shift night`;
      guard.stdin.end(JSON.stringify({ session_id: "host-1", tool_name: "Bash", tool_input: { command }, cwd: project }));
    });

  it("takes a yes in a conversation for the question the agent put last, and for no other", async () => {
    const started = await send(`${app.url}${CHAT_PATHS.sessions}`, { host: "claude", purpose: "plan", projectId: projectIdOf(project) });
    const { id } = (await started.json()) as ChatSessionSummary;
    const replies = async () => {
      const detail = (await (await fetch(`${app.url}${CHAT_PATHS.session(id)}`, { headers: { [AUTH.headerName]: app.key } })).json()) as SessionDetail;
      return detail.events.filter((kept) => kept.event.kind === "turn-end").length;
    };
    let sent = 0;
    const says = async (text: string) => {
      const heard = await send(`${app.url}${CHAT_PATHS.messages(id)}`, { text });
      expect(heard.status, app.log()).toBe(HTTP_STATUS.accepted);
      sent += 1;
      await expect.poll(replies, { timeout: 8_000 }).toBe(sent);
    };
    await says("we need a server for this");
    expect(await guarded(id)).toContain(DAEMONS_QUESTION);
    await says("run the tests first");
    await says("ok");
    expect(await guarded(id), "the ok was to the tests").toContain(DAEMONS_QUESTION);
    await says("yes");
    expect(await guarded(id)).toBe("");
  });

  it("changes nothing for a call that has only the app's key, and puts the change to the person", async () => {
    const asked = await send(at(SHIFT_PATHS.extend), { hours: 5 });
    expect(asked.status, app.log()).toBe(HTTP_STATUS.accepted);
    const answer = (await asked.json()) as ShiftActionReceipt;
    expect(answer.outcome).toBe(SHIFT_OUTCOMES.waiting);
    expect(answer.change).toMatchObject({ kind: "extend", hours: 5, until: null });
    expect(await deadline()).toBe(ends);
    // The same change asked for again is one change, not two.
    await send(at(SHIFT_PATHS.extend), { hours: 5 });
    const { waitingChanges } = await shift();
    expect(waitingChanges).toHaveLength(1);

    const accept = at(SHIFT_PATHS.waitingChange, waitingChanges[0]?.id);
    const unclicked = await send(accept, { accept: true });
    expect(unclicked.status).toBe(HTTP_STATUS.forbidden);
    expect(await unclicked.json()).toMatchObject({ error: SHIFT_ERROR_CODES.notByPerson });
    expect(await deadline()).toBe(ends);

    expect((await send(accept, { accept: true }, byPerson)).status, app.log()).toBe(HTTP_STATUS.ok);
    expect(await deadline()).toBe(ends + 5 * HOUR_S);
    expect((await send(accept, { accept: true }, byPerson)).status).toBe(HTTP_STATUS.notFound);
    expect(await deadline()).toBe(ends + 5 * HOUR_S);
    expect((await shift()).waitingChanges).toEqual([]);
    expect(Date.parse((await shift()).deadline ?? "")).toBe((ends + 5 * HOUR_S) * 1000);
    expect(await readFile(file("runtime/shift-log.md"), "utf8")).toContain("asked in the app");
  });

  it("drops a declined change, and makes the person's own at once", async () => {
    const asked = (await (await send(at(SHIFT_PATHS.rule), DAEMONS)).json()) as ShiftActionReceipt;
    const declined = await send(at(SHIFT_PATHS.waitingChange, asked.change?.id), { accept: false }, byPerson);
    expect(((await declined.json()) as ShiftActionReceipt).outcome).toBe(SHIFT_OUTCOMES.declined);
    expect((await shift()).waitingChanges).toEqual([]);
    await expect(readFile(file("rules.json"), "utf8")).rejects.toThrow();

    const clicked = await send(at(SHIFT_PATHS.rule), DAEMONS, byPerson);
    expect(clicked.status, app.log()).toBe(HTTP_STATUS.ok);
    expect(JSON.parse(await readFile(file("rules.json"), "utf8"))).toEqual({ elevation: { daemons: { policy: "allow" } } });
  });
});
