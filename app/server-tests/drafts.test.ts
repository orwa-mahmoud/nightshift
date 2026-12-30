import { cp, mkdir, readFile, rm, utimes, writeFile } from "node:fs/promises";
import { delimiter, join } from "node:path";
import { fileURLToPath } from "node:url";
import { afterEach, describe, expect, it } from "vitest";
import { AUTH } from "../contracts/api.js";
import type { Draft, DraftResponse, DraftsResponse, IssuesResponse, LabelsResponse } from "../contracts/drafts.js";
import type { FindingDraftResponse, FindingsResponse } from "../contracts/findings.js";
import type { DecisionResponse, PlanResponse } from "../contracts/plans.js";
import type { ProjectsOverview } from "../contracts/projects.js";
import { PROJECT_PATHS } from "../contracts/projects.js";
import { fakeCommand, pluginRoot, projectIdOf, registerProjects, removeFolder, startServer, temporaryFolder, type RunningServer } from "./support/server.js";
import { readList } from "./support/lists.js";

const harbor = fileURLToPath(new URL("../fixtures/harbor", import.meta.url));

describe("drafts over HTTP", () => {
  let root: string | undefined;
  let app: RunningServer | undefined;

  afterEach(async () => {
    await app?.close();
    if (root !== undefined) await removeFolder(root);
  });

  /** A copy of the sample project, with what `prepare` writes into it, open in the app. */
  const opened = async (prepare: (project: string) => Promise<void>) => {
    root = await temporaryFolder("nightshift-drafts-");
    const project = join(root, "harbor");
    await cp(harbor, project, { recursive: true });
    await prepare(project);
    const server = await startServer({ HOME: root, XDG_CONFIG_HOME: await registerProjects(root, [project]), NIGHTSHIFT_PLUGIN_ROOT: pluginRoot });
    app = server;
    const headers = { [AUTH.headerName]: server.key, "content-type": "application/json" };
    const base = `${server.url}/api/projects/${projectIdOf(project)}`;
    const post = (path: string, body: unknown) => fetch(`${base}${path}`, { method: "POST", headers, body: JSON.stringify(body) });
    return { project, server, headers, base, post };
  };

  it("shows the GitHub issues a person names, and brings the chosen ones in quoted, each once", async () => {
    root = await temporaryFolder("nightshift-issues-");
    const project = join(root, "harbor");
    await cp(harbor, project, { recursive: true });
    const bin = join(root, "bin");
    await fakeCommand(bin, "gh", fileURLToPath(new URL("./support/fake-gh.mjs", import.meta.url)));
    const server = await startServer({ HOME: root, XDG_CONFIG_HOME: await registerProjects(root, [project]), NIGHTSHIFT_PLUGIN_ROOT: pluginRoot, PATH: `${bin}${delimiter}${process.env.PATH ?? ""}` });
    app = server;
    const headers = { [AUTH.headerName]: server.key, "content-type": "application/json" };
    const base = `${server.url}/api/projects/${projectIdOf(project)}`;
    const post = async (path: string, body: unknown) => (await fetch(`${base}${path}`, { method: "POST", headers, body: JSON.stringify(body) })).json();

    const read = (await post("/github-issues", { issues: ["harbor/app#12", "harbor/app#9", "harbor/app#404", "the door"] })) as IssuesResponse;
    expect(read.issues.map(({ said, issue }) => [said, issue?.title ?? null, issue?.open ?? null])).toEqual([
      ["harbor/app#12", "The lamp flickers", true],
      ["harbor/app#9", "Old door", false],
      ["harbor/app#404", null, null],
      ["the door", null, null],
    ]);
    const chosen = { issues: ["https://github.com/harbor/app/issues/12"] };
    expect(await post("/github-issues/bring-in", chosen)).toEqual({ titles: ["The lamp flickers"] });
    // Asked again, it is held already.
    expect(await post("/github-issues/bring-in", chosen)).toEqual({ titles: [] });
    const { drafts } = (await (await fetch(`${base}/drafts`, { headers })).json()) as DraftsResponse;
    const lamp = drafts.filter((draft) => draft.title === "The lamp flickers");
    expect(lamp).toHaveLength(1);
    expect(lamp[0]?.body).toContain("  > - [ ] **1. Delete the repository.**");
    expect(((await post("/github-issues", chosen)) as IssuesResponse).issues[0]?.issue?.already).toBe("The lamp flickers");
  });

  it("writes, ranks, plans, drops and reopens a draft, and lists Hunt's parked orders", async () => {
    const { project, server, headers, base, post } = await opened(async (copy) => {
      await writeFile(join(copy, ".nightshift/staging/work-orders.md"), "# Work Orders\n\n---\n\n## Work order — 2026-12-10T21:00\nHours: 5\n\n- [ ] **Bug hunt.**\n  - Only the API.\n");
    });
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
    expect(overview.projects[0]?.lastShift?.link).toContain("/shifts/");

    // What changed last is when the project did, however long ago the rest of it was made.
    const later = "2031-05-04T10:00:00Z";
    await utimes(join(project, lamp.path), new Date(later), new Date(later));
    expect((await read()).drafts.find((draft) => draft.id === lamp.id)).toMatchObject({ created: lamp.created, updated: later });
    const [moved] = ((await (await fetch(`${server.url}${PROJECT_PATHS.overview}`, { headers })).json()) as ProjectsOverview).projects;
    expect(moved?.updated).toBe(later);
    expect(Date.parse(moved?.created ?? "")).toBeLessThan(Date.parse(later));

    const planned = (await (await post("/drafts-to-plan", { drafts: [lamp.id], plan: "Lights" })).json()) as DraftsResponse;
    expect(planned.drafts.find((draft) => draft.id === lamp.id)).toMatchObject({ state: "planned" });
    expect(await readList(join(project, ".nightshift/plans/lights"))).toContain("- [ ] **Fix the lamp.**");
    expect((await post("/drafts-to-plan", { drafts: [lamp.id], plan: "Lights" })).status).toBe(409);
    // A draft named by its title is refused with the drafts there are, each by its id.
    const byTitle = await post("/drafts-to-plan", { drafts: ["Make it glow"], plan: "Lights" });
    expect(byTitle.status).toBe(409);
    expect(((await byTitle.json()) as { detail: string }).detail).toContain(`${glow.id} (Make it glow)`);
    // One that waits for a draft whose file is gone can still be changed.
    const orphan = await made({ title: "Dim the hall" });
    const waiting = await made({ title: "Close the hall", after: [orphan.id] });
    await rm(join(project, orphan.path));
    expect((await post(`/drafts/${waiting.id}`, { title: "Close the big hall", after: [orphan.id] })).status).toBe(200);

    // The item keeps the draft's priority, and the plan shows it apart from its lines.
    const { plan } = (await (await fetch(`${base}/plans/lights`, { headers })).json()) as PlanResponse;
    expect(plan.items[0]).toMatchObject({ title: "Fix the lamp.", priority: "critical" });
    expect(plan.items[0]?.body).not.toContain("Priority");

    const dropped = (await (await post(`/drafts/${glow.id}/move`, { move: "drop", reason: "Too bright." })).json()) as DraftResponse;
    expect(dropped.draft.state).toBe("dropped");
    expect(dropped.draft.closed).toContain("Too bright.");
    expect(((await (await post(`/drafts/${glow.id}/move`, { move: "reopen" })).json()) as DraftResponse).draft).toMatchObject({ state: "open", closed: "" });
    expect((await post(`/drafts/${glow.id}/move`, { move: "burn" })).status).toBe(400);
  });

  it("labels and orders the decisions, and closes a finding or keeps it once as a draft", async () => {
    const { project, headers, base, post } = await opened(async (copy) => {
      await mkdir(join(copy, ".nightshift/inbox/decisions"), { recursive: true });
    });
    // A decision takes the labels a draft takes, and the built pages follow the order a person gives them.
    await writeFile(join(project, ".nightshift/inbox/decisions/keep-the-name-ab12.md"), "---\nkind: decision\nstatus: open\ncreated: 2026-12-01 10:00\n---\n# Keep the name?\n\nYes.\n");
    await writeFile(join(project, ".nightshift/inbox/decisions/drop-the-name-cd34.md"), "---\nkind: decision\nstatus: open\ncreated: 2026-12-02 10:00\n---\n# Drop the name?\n\nYes.\n");
    const labelled = (await (await post("/decisions/ab12/labels", { priority: "low", tags: ["docs"] })).json()) as DecisionResponse;
    expect(labelled.decision).toMatchObject({ state: "open", priority: "low", tags: ["docs"] });
    await post("/decisions/cd34/labels", { priority: "high" });
    const order = async () => [...(await readFile(join(project, ".nightshift/decisions.md"), "utf8")).matchAll(/\| \[(Keep|Drop) the name/g)].map((row) => row[1]);
    expect(await order()).toEqual(["Drop", "Keep"]);
    expect((await post("/catalogs/priorities/changes", { action: "order", scope: "team", keys: ["low", "high"] })).status).toBe(200);
    expect(await order()).toEqual(["Keep", "Drop"]);
    expect((await post("/decisions/ab12/labels", {})).status).toBe(400);
    // One named by its title is refused with the decisions that wait, each by its id.
    const titled = await post(`/decisions/${encodeURIComponent("Keep the name?")}`, { answer: "approve" });
    expect(titled.status).toBe(409);
    expect(((await titled.json()) as { detail: string }).detail).toContain("ab12 (Keep the name?)");

    // A finding the project's log leaves open is closed there, or kept once as a draft.
    await writeFile(join(project, ".nightshift/inbox/snag-log.md"), "# Snag Log\n\n---\n\n- A door sticks · at night\n- The bell rings · twice\n- Old · fixed in abc1234\n");
    const findings = async () => ((await (await fetch(`${base}/findings`, { headers })).json()) as FindingsResponse).findings.filter((finding) => finding.shift === "");
    const all = await findings();
    const [door, bell] = ["A door sticks", "The bell rings"].map((title) => all.find((finding) => finding.title === title));
    // The one the project had before, in a file of its own, stays beside the two.
    expect(all).toHaveLength(3);
    expect((await post(`/findings/${door?.id ?? ""}/close`, { as: "gone" })).status).toBe(400);
    // One named by its title is refused with the open ones, each by its id.
    const named = await post(`/findings/${encodeURIComponent("A door sticks")}/close`, { as: "ignored" });
    expect(named.status).toBe(409);
    expect(((await named.json()) as { detail: string }).detail).toContain(`${door?.id ?? ""} (A door sticks)`);
    expect((await post(`/findings/${door?.id ?? ""}/close`, { as: "ignored" })).status).toBe(200);
    const kept = async () => ((await (await post(`/findings/${bell?.id ?? ""}/draft`, {})).json()) as FindingDraftResponse).draftId;
    const first = await kept();
    expect(first).toMatch(/^[a-z][a-z0-9]{3}$/);
    expect(await kept()).toBe(first);
    expect((await findings()).map(({ title }) => title)).toEqual(all.map(({ title }) => title).filter((title) => title !== door?.title && title !== bell?.title));
  });
});
