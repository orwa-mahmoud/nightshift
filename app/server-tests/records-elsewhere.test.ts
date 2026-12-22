import { appendFile, cp, mkdir, readFile, realpath, rename, writeFile } from "node:fs/promises";
import { dirname, join, sep } from "node:path";
import { fileURLToPath } from "node:url";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { API_PATHS, HTTP_STATUS } from "../contracts/api.js";
import type { ChatAttachment, ChatSessionSummary } from "../contracts/chat.js";
import { CHAT_PATHS } from "../contracts/chat.js";
import { EVENT_TYPES } from "../contracts/events.js";
import type { ProjectHistory } from "../contracts/history.js";
import type { DecisionsResponse, PlansResponse } from "../contracts/plans.js";
import { PLAN_PATHS } from "../contracts/plans.js";
import type { ProjectsResponse } from "../contracts/projects.js";
import type { ShiftDetail, ShiftsResponse } from "../contracts/shifts.js";
import { SHIFT_PATHS } from "../contracts/shifts.js";
import { call, fakeAgentPath, nextEvent, pluginRoot, projectIdOf, registerProjects, removeFolder, startServer, temporaryFolder, WATCH_START_MS, type RunningServer } from "./support/server.js";

const harbor = fileURLToPath(new URL("../fixtures/harbor", import.meta.url));
const RECEIPT = "shifts/tidy-logs/receipts/01-drop-empty-log-lines-t1dy.md";
const LOG = "shifts/tidy-logs/runtime/shift-log.md";

const PLACES: readonly { where: string; folder: string; inProject: string | null }[] = [
  { where: "under another name in the project", folder: "harbor/notes/night", inProject: "notes/night" },
  { where: "in a folder outside the project", folder: "kept/harbor", inProject: null },
];

describe.each(PLACES)("a project that keeps its records $where", ({ folder, inProject }) => {
  let root: string;
  let project: string;
  let records: string;
  /** The records folder as the project names it. */
  let name: string;
  let app: RunningServer;

  const inTheProject = (path: string) => path.replace(":projectId", projectIdOf(project));
  const read = async (path: string): Promise<unknown> => (await call(app, inTheProject(path))).json();
  const openFile = (path: string) => call(app, inTheProject(SHIFT_PATHS.recordFile).replace("*", encodeURIComponent(path)));

  beforeEach(async () => {
    root = await realpath(await temporaryFolder("nightshift-elsewhere-"));
    project = join(root, "harbor");
    records = join(root, folder);
    name = inProject ?? records.split(sep).join("/");
    await cp(harbor, project, { recursive: true });
    await mkdir(dirname(records), { recursive: true });
    await rename(join(project, ".nightshift"), records);
    await writeFile(join(project, ".nightshift-link"), `${records}\n`);
    await writeFile(join(dirname(records), "secret.md"), "# Not a record\n");
    const config = await registerProjects(root, [project]);
    app = await startServer({ HOME: root, XDG_CONFIG_HOME: config, NIGHTSHIFT_PLUGIN_ROOT: pluginRoot, ...(await fakeAgentPath(join(root, "bin"), "claude", join(root, "args.json"))) });
  });

  afterEach(async () => {
    await app.close();
    await removeFolder(root);
  });

  it("shows its plans, shifts, decisions and history, and names the folder they are in", async () => {
    const { projects } = (await read(API_PATHS.projects)) as ProjectsResponse;
    expect(projects).toMatchObject([{ path: project, records: name, state: "ready" }]);

    const { plans } = (await read(PLAN_PATHS.plans)) as PlansResponse;
    expect(plans.map((plan) => plan.path)).toEqual([`${name}/plans/label-the-folders/punch-list.md`, `${name}/plans/retry-a-failed-export/punch-list.md`]);

    const { shifts } = (await read(SHIFT_PATHS.shifts)) as ShiftsResponse;
    expect(shifts.map((shift) => shift.id)).toEqual(expect.arrayContaining(["tidy-logs", "export-notes~export-notes"]));
    const live = (await read(SHIFT_PATHS.shift.replace(":shiftId", "tidy-logs"))) as ShiftDetail;
    expect(live.receipts.map((receipt) => receipt.path)).toContain(`${name}/${RECEIPT}`);

    const { decisions } = (await read(PLAN_PATHS.decisions)) as DecisionsResponse;
    expect(decisions.map((decision) => decision.path)).toEqual(
      expect.arrayContaining(["inbox/decisions/keep-the-column-name-k7qm.md", "shifts/tidy-logs/inbox/decisions/ship-the-tidy-pass-tonight-a9ns.md"]),
    );

    const history = (await read(API_PATHS.projectHistory)) as ProjectHistory;
    expect(history.indexPath).toBe(`${name}/archive/history-index.md`);
    expect(history.entries.map((entry) => entry.records)).toEqual(["export-notes~export-notes"]);
  });

  it("opens and attaches a record by each path that names it, and refuses a file beside the records", async () => {
    const session = (await (await call(app, CHAT_PATHS.sessions, { host: "claude", purpose: "plan", projectId: projectIdOf(project) })).json()) as ChatSessionSummary;
    const attach = (path: string) => call(app, CHAT_PATHS.attachments(session.id), { record: "receipt", path });
    const text = await readFile(join(records, RECEIPT), "utf8");
    for (const path of [`${name}/${RECEIPT}`, `.nightshift/${RECEIPT}`, RECEIPT]) {
      const file = await openFile(path);
      expect(file.status, path).toBe(HTTP_STATUS.ok);
      expect(await file.text(), path).toBe(text);
      const attached = await attach(path);
      expect(attached.status, path).toBe(HTTP_STATUS.created);
      expect((await attached.json()) as ChatAttachment).toMatchObject({ kind: "record", name: "01-drop-empty-log-lines-t1dy.md", present: true });
    }
    const beside = join(dirname(records), "secret.md").split(sep).join("/");
    for (const path of ["../secret.md", ".nightshift/../secret.md", `${name}/../secret.md`, beside]) {
      expect((await openFile(path)).status, path).toBe(HTTP_STATUS.notFound);
      expect((await attach(path)).status, path).toBe(HTTP_STATUS.notFound);
    }
  });

  it("tells an open screen of a record written there, and of the moment it adds to the shift", async () => {
    const changed = await nextEvent(app, (event) => event.type === EVENT_TYPES.recordsChanged && event.paths.includes(`${name}/${LOG}`));
    const moment = await nextEvent(app, (event) => event.type === EVENT_TYPES.timeline);
    await new Promise((resolve) => setTimeout(resolve, WATCH_START_MS));
    await appendFile(join(records, LOG), "\n2026-12-01 22:45 (UTC+04:00) · watchman: revival returned — the night continues\n");
    expect(await changed.event).toMatchObject({ projectId: projectIdOf(project) });
    changed.close();
    expect(await moment.event).toMatchObject({ projectId: projectIdOf(project), shiftId: "tidy-logs", event: { kind: "revival" } });
    moment.close();
  });
});
