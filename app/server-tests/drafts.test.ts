import { cp, mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { afterEach, describe, expect, it } from "vitest";
import { AUTH } from "../contracts/api.js";
import type { Draft, DraftResponse, DraftsResponse, LabelsResponse } from "../contracts/drafts.js";
import type { ProjectsOverview } from "../contracts/projects.js";
import { PROJECT_PATHS } from "../contracts/projects.js";
import { pluginRoot, projectIdOf, registerProjects, type RunningServer, startServer } from "./support/server.js";

const harbor = fileURLToPath(new URL("../fixtures/harbor", import.meta.url));

describe("drafts over HTTP", () => {
  let root: string | undefined;
  let app: RunningServer | undefined;

  afterEach(async () => {
    await app?.close();
    if (root !== undefined) await rm(root, { recursive: true, force: true });
  });

  it("writes, ranks, plans, drops and reopens a draft, and lists Hunt's parked orders", async () => {
    root = await mkdtemp(join(tmpdir(), "nightshift-drafts-"));
    const project = join(root, "harbor");
    await cp(harbor, project, { recursive: true });
    const staging = join(project, ".nightshift/staging");
    await writeFile(join(staging, "work-orders.md"), "# Work Orders\n\n---\n\n## Work order — 2026-12-10T21:00\nHours: 5\n\n- [ ] **Bug hunt.**\n  - Only the API.\n");
    const server = await startServer({ HOME: root, XDG_CONFIG_HOME: await registerProjects(root, [project]), NIGHTSHIFT_PLUGIN_ROOT: pluginRoot });
    app = server;
    const headers = { [AUTH.headerName]: server.key, "content-type": "application/json" };
    const base = `${server.url}/api/projects/${projectIdOf(project)}`;
    const post = async (path: string, body: unknown) => fetch(`${base}${path}`, { method: "POST", headers, body: JSON.stringify(body) });
    const read = async () => (await (await fetch(`${base}/drafts`, { headers })).json()) as DraftsResponse;

    const labels = (await (await fetch(`${base}/labels`, { headers })).json()) as LabelsResponse;
    expect(labels.priorities.map((label) => label.key)).toEqual(["critical", "high", "medium", "low"]);
    expect((await read()).orders).toEqual([{ title: "Bug hunt", body: "- Only the API.", created: "2026-12-10T21:00", hours: "5" }]);

    const made = async (fields: unknown): Promise<Draft> => {
      const answer = await post("/drafts", fields);
      expect(answer.status).toBe(200);
      return ((await answer.json()) as DraftResponse).draft;
    };
    const lamp = await made({ title: "Fix the lamp", body: "- Verify: it lights.\n\n- Keep the switch.", priority: "high", tags: ["bug"] });
    expect(lamp).toMatchObject({ kind: "draft", state: "open", title: "Fix the lamp", body: "- Verify: it lights.\n\n- Keep the switch.", priority: "high", tags: ["bug"] });
    const glow = await made({ title: "Make it glow", kind: "idea", after: [lamp.id] });
    expect(glow).toMatchObject({ kind: "idea", after: [lamp.id], priority: null });
    expect((await post("/drafts", { title: " " })).status).toBe(400);
    // The lamp cannot wait for what waits for it.
    expect((await post(`/drafts/${lamp.id}`, { after: [glow.id] })).status).toBe(409);

    const changed = (await (await post(`/drafts/${lamp.id}`, { priority: "critical", tags: [] })).json()) as DraftResponse;
    expect(changed.draft).toMatchObject({ priority: "critical", tags: [], body: lamp.body });

    const overview = (await (await fetch(`${server.url}${PROJECT_PATHS.overview}`, { headers })).json()) as ProjectsOverview;
    expect(overview.projects[0]?.draftsWaiting).toMatchObject({ ideas: 1, orders: 1 });

    const planned = (await (await post("/drafts-to-plan", { drafts: [lamp.id], plan: "Lights" })).json()) as DraftsResponse;
    expect(planned.drafts.find((draft) => draft.id === lamp.id)).toMatchObject({ state: "planned" });
    expect(await readFile(join(staging, "plans/lights.md"), "utf8")).toContain("- [ ] **Fix the lamp.**");
    expect((await post("/drafts-to-plan", { drafts: [lamp.id], plan: "Lights" })).status).toBe(409);

    const dropped = (await (await post(`/drafts/${glow.id}/move`, { move: "drop", reason: "Too bright." })).json()) as DraftResponse;
    expect(dropped.draft.state).toBe("dropped");
    expect(dropped.draft.closed).toContain("Too bright.");
    expect(((await (await post(`/drafts/${glow.id}/move`, { move: "reopen" })).json()) as DraftResponse).draft).toMatchObject({ state: "open", closed: "" });
    expect((await post(`/drafts/${glow.id}/move`, { move: "burn" })).status).toBe(400);
  });
});
