import { existsSync } from "node:fs";
import { mkdir, readFile, writeFile } from "node:fs/promises";
import { dirname, join } from "node:path";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { API_PATHS } from "../contracts/api.js";
import { DRAFT_PATHS, type DraftsResponse } from "../contracts/drafts.js";
import { HEALTH_PATHS, RETENTION_QUERY, type RetentionPreview } from "../contracts/health.js";
import type { ProjectHistory } from "../contracts/history.js";
import { PLAN_PATHS } from "../contracts/plans.js";
import { PROJECT_PATHS, type ProjectsOverview } from "../contracts/projects.js";
import { CARRIED_KINDS, ITEM_BECOMES, ITEM_CLOSINGS, PAUSE_REASONS, SHIFT_ERROR_CODES, SHIFT_PLACES, SHIFT_STATES, type ShiftDetail, type ShiftsResponse } from "../contracts/shifts.js";
import { call, nsChildEnv, nsExit, pluginRoot, projectIdOf, registerProjects, removeFolder, type RunningServer, startServer, temporaryFolder } from "./support/server.js";
import { CONTRACT, readList, writeList } from "./support/lists.js";

const LIST = `# Punch List — Light the hall

## Items

- [x] **1. Wire the lamp.** <!-- id: aa11 -->
- [x] **2. Dim the lamp.** <!-- id: bb22 -->
- [ ] **3. Count the bulbs.** <!-- id: cc33 -->
`;
const SUMMARY = `# Light the hall

## 1. Wire the lamp. <!-- id: aa11 -->
Outcome: The lamp turns on.
Verification: Switched it ten times.
`;

describe("a project's filed, paused and condensed shifts over HTTP", () => {
  let root: string;
  let project: string;
  let app: RunningServer;

  const file = async (path: string, text: string): Promise<void> => {
    const at = join(project, ".nightshift", path);
    await mkdir(dirname(at), { recursive: true });
    await writeFile(at, text);
  };
  const list = (shift: string, text: string) => writeList(join(project, ".nightshift/shifts", shift), text);
  const read = async <T>(path: string): Promise<T> => (await (await call(app, path)).json()) as T;
  const shifts = () => `/api/projects/${projectIdOf(project)}/shifts`;

  beforeEach(async () => {
    root = await temporaryFolder("nightshift-filing-");
    project = join(root, "hall");
    // Who answers a decision is the Git user's name.
    await writeFile(join(root, ".gitconfig"), "[user]\n\tname = tester\n");
    await file("state-version", "5\n");
    await file("rules.json", await readFile(join(pluginRoot, "config/nightshift-rules-template.json"), "utf8"));
    for (const name of ["night", "day"]) {
      await list(name, LIST);
      await file(`shifts/${name}/inbox/snag-log.md`, "# Snag Log\n\n---\n\n- the switch sticks · seen twice\n");
      await file(`shifts/${name}/inbox/decisions/colour-ab12.md`, `---\nkind: decision\nshift: ${name}\nitem: Item 3\nstatus: open\ncreated: 2026-12-11 01:00\n---\n# Which colour?\n\nWarm or cold?\n`);
      await file(`shifts/${name}/runtime/.ended`, `shiftId=${name === "night" ? "abcdef0123456789" : "bbcdef0123456789"}\nshiftName=${name}\n`);
    }
    await file("shifts/day/runtime/usage/marks.tsv", "1797600000\ttool\n");
    await file("shifts/day/runtime/usage/pauses.tsv", "1797603600\tthe deadline passed\n");
    const filed = await nsExit(["archive-receipts", "--project", project, "--shift", "night", "--carry-forward"], { cwd: project, env: nsChildEnv() });
    expect(filed.code).toBe(0);
    await file("archive/history/shifts/night.md", SUMMARY);
    await file("archive/history-index.md", "# Archived shifts\n\n## night — Light the hall\n\noutcome: 2/3 ticked\n\n## 2026-10-02 — Paint the door\n\noutcome: 1/1 ticked\n");
    const config = await registerProjects(root, [project]);
    app = await startServer({ HOME: root, XDG_CONFIG_HOME: config, NIGHTSHIFT_PLUGIN_ROOT: pluginRoot });
  });

  afterEach(async () => {
    await app.close();
    await removeFolder(root);
  });

  it("says where each piece of open work went, and each is there", async () => {
    const listed = (await read<ShiftsResponse>(shifts())).shifts.find((shift) => shift.place === SHIFT_PLACES.filed);
    expect(listed).toMatchObject({ state: SHIFT_STATES.stopped, open: 1, pause: null, itemTitles: ["Wire the lamp.", "Dim the lamp.", "Count the bulbs."] });
    const { carried } = await read<ShiftDetail>(`${shifts()}/${encodeURIComponent(listed?.id ?? "")}`);
    expect(carried.map((record) => record.kind).toSorted()).toEqual([CARRIED_KINDS.decision, CARRIED_KINDS.item, CARRIED_KINDS.snag]);
    expect(carried.filter((record) => !existsSync(join(project, record.path)))).toEqual([]);
    const { drafts } = await read<DraftsResponse>(DRAFT_PATHS.drafts.replace(":projectId", projectIdOf(project)));
    expect(carried.find((record) => record.kind === CARRIED_KINDS.item)).toMatchObject({ status: "open", itemId: "cc33", recordId: drafts[0]?.id });
    expect(carried.find((record) => record.kind === CARRIED_KINDS.decision)).toMatchObject({ itemId: null, recordId: "ab12" });
  });

  it("tells a shift whose records are there from one only the index names, and what a summary does not cover", async () => {
    const history = await read<ProjectHistory>(API_PATHS.projectHistory.replace(":projectId", projectIdOf(project)));
    expect(history.entries.map((entry) => [entry.folder, entry.records])).toEqual([["night", "night~night"], ["2026-10-02", null]]);
    expect(history.summaries).toHaveLength(1);
    expect(history.summaries[0]).toMatchObject({ folder: "night", records: "night~night", completed: 2, covered: 1, missing: ["2. Dim the lamp."] });
    expect(history.summaries[0]?.items[0]).toMatchObject({ id: "aa11", outcome: "The lamp turns on.", decisions: null });
  });

  it("says why a live shift is paused, and resumes neither one no agent is known for nor a filed one", async () => {
    const day = (await read<ShiftsResponse>(shifts())).shifts.find((shift) => shift.id === "day");
    expect(day?.pause).toMatchObject({ why: PAUSE_REASONS.deadline, to: null });
    const refused = await call(app, `${shifts()}/day/resume`, {});
    expect(refused.status).toBe(409);
    expect(await refused.json()).toMatchObject({ error: SHIFT_ERROR_CODES.actionFailed, detail: expect.stringContaining("choose one") as string });
    const filed = await call(app, `${shifts()}/${encodeURIComponent("night~night")}/resume`, { host: "claude" });
    expect(filed.status).toBe(409);
    expect((await call(app, `${shifts()}/day/resume`, { host: "Not A Host" })).status).toBe(400);
    expect(existsSync(join(project, ".nightshift/shifts/night"))).toBe(false);
  });

  it("files a paused shift on request, carries its open work, and names its place in the Archive", async () => {
    const filed = await call(app, `${shifts()}/day/file`, { items: [{ id: "cc33", becomes: ITEM_BECOMES.drafts }], keepDecisions: ["ab12"] });
    expect([filed.status, await filed.json()]).toEqual([200, { outcome: "filed", shiftId: "day~day" }]);
    expect(existsSync(join(project, ".nightshift/shifts/day"))).toBe(false);
    const detail = await read<ShiftDetail>(`${shifts()}/${encodeURIComponent("day~day")}`);
    expect(detail).toMatchObject({ place: SHIFT_PLACES.filed });
    expect(detail.carried).toHaveLength(3);
    expect((await call(app, `${shifts()}/${encodeURIComponent("day~day")}/file`, {})).status).toBe(409);
  });

  it("counts what waits in each live shift, at work or finished, until it is answered or closed", async () => {
    await list("dawn", LIST);
    await file("shifts/dawn/runtime/.shift-armed", "");
    const decision = (status: string) => file("shifts/dawn/inbox/decisions/shade-cd34.md", `---\nkind: decision\nshift: dawn\nitem: Item 3\nstatus: ${status}\ncreated: 2026-12-11 01:00\n---\n# Which shade?\n\nDark or light?\n`);
    const snag = (end: string) => file("shifts/dawn/inbox/snag-log.md", `# Snag Log\n\n---\n\n- the lamp flickers · seen once${end}\n`);
    await decision("open");
    await snag("");
    const waits = async () => Object.fromEntries((await read<ShiftsResponse>(shifts())).shifts.map((shift) => [shift.id, shift.waits]));
    const page = async () => (await read<ShiftDetail>(`${shifts()}/dawn`)).waits;
    const overview = async () => (await read<ProjectsOverview>(PROJECT_PATHS.overview)).projects[0];
    expect(await waits()).toEqual({ day: { decisions: 1, findings: 1 }, dawn: { decisions: 1, findings: 1 }, "night~night": undefined });
    expect(await page()).toEqual({ decisions: 1, findings: 1 });
    const before = await overview();
    await decision("answered");
    expect(await waits()).toMatchObject({ dawn: { decisions: 0, findings: 1 } });
    expect(await page()).toEqual({ decisions: 0, findings: 1 });
    expect((await overview())?.openDecisions.total).toBe((before?.openDecisions.total ?? 0) - 1);
    await snag(" · fixed · 2026-12-12");
    expect((await waits()).dawn).toBeUndefined();
    expect(await page()).toBeUndefined();
    expect((await overview())?.openFindings.total).toBe((before?.openFindings.total ?? 0) - 1);
  });

  it("moves nothing while an open item or decision has no choice, and names each", async () => {
    const chosen = [{}, { items: [{ id: "cc33", becomes: ITEM_BECOMES.notNeeded }] }, { keepDecisions: ["ab12"] }];
    const refusals: string[] = [];
    for (const request of chosen) {
      const refused = await call(app, `${shifts()}/day/file`, request);
      expect(refused.status).toBe(409);
      refusals.push(((await refused.json()) as { detail: string }).detail);
    }
    expect(refusals[0]).toContain("cc33");
    expect(refusals[0]).toContain("ab12");
    expect(refusals[1]).not.toContain("cc33");
    expect(refusals[2]).not.toContain("ab12");
    expect((await call(app, `${shifts()}/day/file`, { items: [{ id: "cc33", becomes: "later" }] })).status).toBe(400);
    expect(await readList(join(project, ".nightshift/shifts/day"))).toBe(LIST);
  });

  it("closes an item without a draft, and files a decision answered first with its answer instead of carrying it", async () => {
    const answered = await call(app, PLAN_PATHS.decision.replace(":projectId", projectIdOf(project)).replace(":decisionId", "ab12"), { answer: "answer", note: "Warm." });
    expect(answered.status).toBe(200);
    const filed = await call(app, `${shifts()}/day/file`, { items: [{ id: "cc33", becomes: ITEM_BECOMES.alreadyDone }] });
    expect(filed.status).toBe(200);
    const detail = await read<ShiftDetail>(`${shifts()}/${encodeURIComponent("day~day")}`);
    expect(detail.items.map(({ id, closing }) => [id, closing])).toEqual([["aa11", null], ["bb22", null], ["cc33", ITEM_CLOSINGS.alreadyDone]]);
    expect(detail).toMatchObject({ open: 0, ticked: 2, closed: 1 });
    expect(detail.carried.map((record) => record.kind)).toEqual([CARRIED_KINDS.snag]);
    expect(await readFile(join(project, ".nightshift/archive/day/inbox/decisions/colour-ab12.md"), "utf8")).toContain("Warm.");
  });

  it("says what archiving each live shift carries, archives a finished one whole, and refuses one at work until it is stopped", async () => {
    await list("dusk", LIST.replace("- [ ] **3.", "- [x] **3."));
    await file("shifts/dusk/inbox/snag-log.md", "# Snag Log\n\n---\n\n- the dimmer hums · seen once\n");
    await file("shifts/dusk/runtime/.ended", "shiftId=cbcdef0123456789\nshiftName=dusk\n");
    await list("dawn", LIST);
    await file("shifts/dawn/runtime/.shift-armed", "");
    const live = (await read<ShiftsResponse>(shifts())).shifts;
    const leaves = (id: string) => live.find((shift) => shift.id === id)?.leaves;
    expect(leaves("day")).toEqual({ items: [{ id: "cc33", title: "Count the bulbs." }], decisions: [{ id: "ab12", title: "Which colour?" }], findings: 1 });
    expect(leaves("dusk")).toEqual({ items: [], decisions: [], findings: 1 });
    expect(leaves("dawn")).toBeNull();
    expect(live.find((shift) => shift.place === SHIFT_PLACES.filed)?.leaves).toBeNull();

    const atWork = await call(app, `${shifts()}/dawn/file`, {});
    expect(atWork.status).toBe(409);
    expect(await atWork.json()).toMatchObject({ detail: expect.stringContaining("stop it first") as string });
    expect(existsSync(join(project, ".nightshift/shifts/dawn"))).toBe(true);

    const filed = await call(app, `${shifts()}/dusk/file`, {});
    expect([filed.status, await filed.json()]).toEqual([200, { outcome: "filed", shiftId: "dusk~dusk" }]);
    expect(existsSync(join(project, ".nightshift/shifts/dusk"))).toBe(false);
    const detail = await read<ShiftDetail>(`${shifts()}/${encodeURIComponent("dusk~dusk")}`);
    expect(detail).toMatchObject({ place: SHIFT_PLACES.filed, state: SHIFT_STATES.ended, ticked: 3 });
    expect(detail.carried.map((record) => record.kind)).toEqual([CARRIED_KINDS.snag]);
  });

  it("archives a shift whose items are all done and that nobody works on once it is stopped, which leaves it no pause to go on from", async () => {
    await list("dusk", LIST.replace("- [ ] **3.", "- [x] **3."));
    await file("shifts/dusk/runtime/.shift-armed", "");
    expect((await call(app, `${shifts()}/dusk/file`, {})).status).toBe(409);
    expect((await call(app, `${shifts()}/dusk/stop`, {})).status).toBe(200);
    const stopped = (await read<ShiftsResponse>(shifts())).shifts.find((shift) => shift.id === "dusk");
    expect(stopped).toMatchObject({ state: SHIFT_STATES.ended, open: 0, pause: null, leaves: { items: [] } });
    const filed = await call(app, `${shifts()}/dusk/file`, {});
    // Its folder in the Archive is named by its punch list.
    expect([filed.status, await filed.json()]).toEqual([200, { outcome: "filed", shiftId: "light-the-hall~light-the-hall" }]);
  });

  it("offers a summarized shift's originals only once its summary covers every completed item", async () => {
    const path = HEALTH_PATHS.retention.replace(":projectId", projectIdOf(project));
    const preview = () => read<RetentionPreview>(`${path}?${RETENTION_QUERY.condensed}=1`);
    expect(await preview()).toMatchObject({ candidates: [], protected: [{ why: "notCovered" }] });
    await file("archive/history/shifts/night.md", `${SUMMARY}\n## 2. Dim the lamp. <!-- id: bb22 -->\nOutcome: It dims.\nVerification: Seen.\n`);
    // What the shift left open still links to it, so it stays until that is settled.
    expect(await preview()).toMatchObject({ candidates: [], protected: [{ why: "referenced" }] });
    for (const folder of ["inbox", "staging"]) await removeFolder(join(project, ".nightshift", folder));
    const [night] = (await preview()).candidates;
    expect(night?.contents.some((one) => one.endsWith(CONTRACT))).toBe(true);
    const done = await call(app, path, { condensed: true, approved: [{ path: night?.path, fingerprint: night?.fingerprint }] });
    expect(await done.json()).toMatchObject({ removed: [{ path: night?.path }], skipped: [] });
    expect(existsSync(join(project, ".nightshift/archive/night"))).toBe(false);
  });

  it("names the project's last shift in the overview", async () => {
    const { projects } = await read<ProjectsOverview>(PROJECT_PATHS.overview);
    expect(projects[0]?.lastShift).toMatchObject({ link: `/projects/${projectIdOf(project)}/shifts/day` });
  });
});
