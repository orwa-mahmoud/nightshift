import { mkdir, readFile, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { AUTH, HTTP_STATUS } from "../contracts/api.js";
import { PERSON_CLICK_HEADER } from "../contracts/delegation.js";
import type { RunActionReceipt, RunDetail } from "../contracts/runs.js";
import { RUN_ERROR_CODES, RUN_OUTCOMES, RUN_PATHS } from "../contracts/runs.js";
import { pluginRoot, projectIdOf, registerProjects, removeFolder, startServer, temporaryFolder, type RunningServer } from "./support/server.js";

const HOUR_S = 3600;
const DAEMONS = { rule: "elevation.daemons.policy", value: "allow", scope: "shift" };

describe("changing a running shift from the app", () => {
  let root: string;
  let project: string;
  let app: RunningServer;
  let ends: number;
  const byPerson = { [PERSON_CLICK_HEADER]: "1", "sec-fetch-site": "same-origin" };
  const at = (path: string, changeId = "") => `${app.url}${path.replace(":projectId", projectIdOf(project)).replace(":runId", "night").replace(":changeId", changeId)}`;
  const send = (url: string, body: unknown, extra: Record<string, string> = {}) =>
    fetch(url, { method: "POST", headers: { [AUTH.headerName]: app.key, "content-type": "application/json", ...extra }, body: JSON.stringify(body) });
  const shift = async () => (await (await fetch(at(RUN_PATHS.run), { headers: { [AUTH.headerName]: app.key } })).json()) as RunDetail;
  const file = (path: string) => join(project, ".nightshift", "shifts", "night", path);
  const deadline = async () => Number(await readFile(file("runtime/deadline"), "utf8"));

  beforeEach(async () => {
    root = await temporaryFolder("nightshift-changes-");
    project = join(root, "harbor");
    ends = Math.floor(Date.now() / 1000) + HOUR_S;
    await mkdir(file("runtime"), { recursive: true });
    await writeFile(join(project, ".nightshift", "state-version"), "4\n");
    await writeFile(join(project, ".nightshift", "rules.json"), '{"elevation": {"daemons": {"policy": "deny"}}}\n');
    await writeFile(file("punch-list.md"), "# Punch List — night\n\n## Items\n\n- [ ] **1. One.** <!-- id: aa11 -->\n");
    await writeFile(file("runtime/.shift-armed"), "");
    await writeFile(file("runtime/deadline"), `${String(ends)}\n`);
    const config = await registerProjects(root, [project]);
    app = await startServer({ HOME: root, XDG_CONFIG_HOME: config, NIGHTSHIFT_PLUGIN_ROOT: pluginRoot });
  });

  afterEach(async () => {
    await app.close();
    await removeFolder(root);
  });

  it("changes nothing for a call that has only the app's key, and puts the change to the person", async () => {
    const asked = await send(at(RUN_PATHS.extend), { hours: 5 });
    expect(asked.status, app.log()).toBe(HTTP_STATUS.accepted);
    const answer = (await asked.json()) as RunActionReceipt;
    expect(answer.outcome).toBe(RUN_OUTCOMES.waiting);
    expect(answer.change).toMatchObject({ kind: "extend", hours: 5, until: null });
    expect(await deadline()).toBe(ends);
    // The same change asked for again is one change, not two.
    await send(at(RUN_PATHS.extend), { hours: 5 });
    const { waitingChanges } = await shift();
    expect(waitingChanges).toHaveLength(1);

    const accept = at(RUN_PATHS.waitingChange, waitingChanges[0]?.id);
    const unclicked = await send(accept, { accept: true });
    expect(unclicked.status).toBe(HTTP_STATUS.forbidden);
    expect(await unclicked.json()).toMatchObject({ error: RUN_ERROR_CODES.notByPerson });
    expect(await deadline()).toBe(ends);

    expect((await send(accept, { accept: true }, byPerson)).status, app.log()).toBe(HTTP_STATUS.ok);
    expect(await deadline()).toBe(ends + 5 * HOUR_S);
    expect((await send(accept, { accept: true }, byPerson)).status).toBe(HTTP_STATUS.notFound);
    expect(await deadline()).toBe(ends + 5 * HOUR_S);
    expect((await shift()).waitingChanges).toEqual([]);
    expect(await readFile(file("runtime/shift-log.md"), "utf8")).toContain("asked in the app");
  });

  it("drops a declined change, and makes the person's own at once", async () => {
    const asked = (await (await send(at(RUN_PATHS.rule), DAEMONS)).json()) as RunActionReceipt;
    const declined = await send(at(RUN_PATHS.waitingChange, asked.change?.id), { accept: false }, byPerson);
    expect(((await declined.json()) as RunActionReceipt).outcome).toBe(RUN_OUTCOMES.declined);
    expect((await shift()).waitingChanges).toEqual([]);
    await expect(readFile(file("rules.json"), "utf8")).rejects.toThrow();

    const clicked = await send(at(RUN_PATHS.rule), DAEMONS, byPerson);
    expect(clicked.status, app.log()).toBe(HTTP_STATUS.ok);
    expect(JSON.parse(await readFile(file("rules.json"), "utf8"))).toEqual({ elevation: { daemons: { policy: "allow" } } });
  });
});
