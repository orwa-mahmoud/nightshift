import { execFile } from "node:child_process";
import { appendFile, cp, mkdir, readFile, realpath, rename, rm, stat, writeFile } from "node:fs/promises";
import { dirname, join, sep } from "node:path";
import { fileURLToPath } from "node:url";
import { promisify } from "node:util";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { API_PATHS, AUTH, HTTP_STATUS } from "../contracts/api.js";
import type { ChatAttachment, ChatSessionSummary, QueueResponse } from "../contracts/chat.js";
import { CHAT_PATHS, QUEUE_OPS } from "../contracts/chat.js";
import { PERSON_CLICK_HEADER } from "../contracts/delegation.js";
import { EVENT_TYPES } from "../contracts/events.js";
import type { ProjectHistory } from "../contracts/history.js";
import type { DecisionsResponse, PlansResponse } from "../contracts/plans.js";
import { PLAN_PATHS } from "../contracts/plans.js";
import type { ProjectRecords, ProjectsResponse, ProjectSummary, RecordsResponse, RecordsWay, SetupResponse } from "../contracts/projects.js";
import { PROJECT_PATHS } from "../contracts/projects.js";
import type { ShiftDetail, ShiftsResponse } from "../contracts/shifts.js";
import { SHIFT_PATHS } from "../contracts/shifts.js";
import { call, fakeAgentPath, followed, heardOnceWritten, nextEvent, pluginRoot, projectIdOf, registerProjects, removeFolder, startServer, temporaryFolder, type RunningServer } from "./support/server.js";

const harbor = fileURLToPath(new URL("../fixtures/harbor", import.meta.url));
const RECEIPT = "shifts/tidy-logs/receipts/01-drop-empty-log-lines-t1dy.md";
const LOG = "shifts/tidy-logs/runtime/shift-log.md";
/** What the sample project's shift leaves while it is at work. */
const AT_WORK = "shifts/tidy-logs/runtime/.shift-armed";
const LINK = ".nightshift-link";
const run = promisify(execFile);

/** The folder at `path` as the app names it. */
const shown = (path: string) => path.split(sep).join("/");
const exists = (path: string) => stat(path).then(() => true, () => false);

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
    name = inProject ?? shown(records);
    await cp(harbor, project, { recursive: true });
    await mkdir(dirname(records), { recursive: true });
    await rename(join(project, ".nightshift"), records);
    await writeFile(join(project, LINK), `${records}\n`);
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
    expect(projects).toMatchObject([{ path: project, records: { folder: shown(records), name, chosenBy: "link", other: null, before: [], trouble: null }, state: "ready" }]);

    const { plans } = (await read(PLAN_PATHS.plans)) as PlansResponse;
    expect(plans.map((plan) => plan.path)).toEqual([`${name}/plans/label-the-folders/contract.md`, `${name}/plans/retry-a-failed-export/contract.md`]);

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
    const beside = shown(join(dirname(records), "secret.md"));
    for (const path of ["../secret.md", ".nightshift/../secret.md", `${name}/../secret.md`, beside]) {
      expect((await openFile(path)).status, path).toBe(HTTP_STATUS.notFound);
      expect((await attach(path)).status, path).toBe(HTTP_STATUS.notFound);
    }
  });

  it("tells an open screen of a record written there, and of the moment it adds to the shift", async () => {
    await followed(app, join(records, LOG), `${name}/${LOG}`);
    const changed = await nextEvent(app, (event) => event.type === EVENT_TYPES.recordsChanged && event.paths.includes(`${name}/${LOG}`));
    const moment = await nextEvent(app, (event) => event.type === EVENT_TYPES.timeline);
    await appendFile(join(records, LOG), "\n2026-12-01 22:45 (UTC+04:00) · watchman: revival returned — the night continues\n");
    expect(await changed.event).toMatchObject({ projectId: projectIdOf(project) });
    changed.close();
    expect(await moment.event).toMatchObject({ projectId: projectIdOf(project), shiftId: "tidy-logs", event: { kind: "revival" } });
    moment.close();
  });
});

describe("the folder a project keeps its records in, from the app", () => {
  let root: string;
  let project: string;
  let app: RunningServer;

  const start = async () => {
    const config = await registerProjects(root, [project]);
    app = await startServer({ HOME: root, XDG_CONFIG_HOME: config, NIGHTSHIFT_PLUGIN_ROOT: pluginRoot, ...(await fakeAgentPath(join(root, "bin"), "claude", join(root, "args.json"))) });
  };
  const listed = async (): Promise<ProjectSummary> => {
    const { projects } = (await (await call(app, API_PATHS.projects)).json()) as ProjectsResponse;
    const [only] = projects;
    if (only === undefined) throw new Error("the project is not listed");
    return only;
  };
  const recordsOf = (summary: ProjectSummary): ProjectRecords => {
    if (typeof summary.records !== "object") throw new Error("the core does not say where the records are");
    return summary.records;
  };
  const plans = async () => {
    const answer = (await (await call(app, PLAN_PATHS.plans.replace(":projectId", projectIdOf(project)))).json()) as PlansResponse;
    return answer.plans.map((plan) => plan.path);
  };
  const change = async (way: RecordsWay, folder: string, apply: boolean) =>
    (await (await call(app, PROJECT_PATHS.records, { projectId: projectIdOf(project), way, folder, apply })).json()) as RecordsResponse;

  beforeEach(async () => {
    root = await realpath(await temporaryFolder("nightshift-rehome-"));
    project = join(root, "harbor");
  });

  afterEach(async () => {
    await app.close();
    await removeFolder(root);
  });

  describe("of a project with records", () => {
    const [labels, retry] = ["plans/label-the-folders/contract.md", "plans/retry-a-failed-export/contract.md"];

    beforeEach(async () => {
      await cp(harbor, project, { recursive: true });
      await rm(join(project, ".nightshift", AT_WORK));
      await start();
    });

    // Windows moves no folder while something in it is watched.
    it.skipIf(process.platform === "win32")("tells an open screen when the whole project goes, and when it is back with other records", async () => {
      const away = join(root, "away");
      const shiftPath = SHIFT_PATHS.shift.replace(":projectId", projectIdOf(project)).replace(":shiftId", "tidy-logs");
      const titleNow = async () => ((await (await call(app, shiftPath)).json()) as ShiftDetail).title;
      const title = await titleNow();
      await followed(app, join(project, ".nightshift", LOG), `.nightshift/${LOG}`);
      const told = async (change: () => Promise<unknown>) => {
        const list = await nextEvent(app, (event) => event.type === EVENT_TYPES.projectsChanged);
        const records = await nextEvent(app, (event) => event.type === EVENT_TYPES.recordsChanged && event.projectId === projectIdOf(project));
        await change();
        await Promise.all([list.event, records.event]);
        list.close();
        records.close();
      };

      await told(() => rename(project, away));
      expect((await listed()).state).toBe("missing");
      expect((await call(app, shiftPath)).status).toBe(HTTP_STATUS.notFound);

      const file = join(away, ".nightshift", "shifts", "tidy-logs", "contract.md");
      await writeFile(file, (await readFile(file, "utf8")).replace(title, "Sweep the logs"));
      await told(() => rename(away, project));
      expect((await listed()).state).toBe("ready");
      expect(await titleNow()).toBe("Sweep the logs");
    });

    it("says what a move does and changes nothing, then moves the records under an open screen", async () => {
      const preview = await change("move", "night-notes", false);
      expect(preview, preview.said).toMatchObject({ able: true, done: false, from: shown(join(project, ".nightshift")), to: shown(join(project, "night-notes")) });
      expect(await listed()).toMatchObject({ state: "ready", records: { name: ".nightshift", chosenBy: "default" } });
      expect(await exists(join(project, "night-notes"))).toBe(false);

      await followed(app, join(project, ".nightshift", LOG), `.nightshift/${LOG}`);
      const heard = await nextEvent(app, (event) => event.type === EVENT_TYPES.recordsChanged && event.paths.includes("night-notes"));
      const moved = await change("move", "night-notes", true);
      expect(moved.done, moved.said).toBe(true);
      expect(await heard.event).toMatchObject({ projectId: projectIdOf(project) });
      heard.close();
      expect(await listed()).toMatchObject({ state: "ready", records: { folder: shown(join(project, "night-notes")), name: "night-notes", chosenBy: "list", trouble: null } });
      expect(await plans()).toEqual([`night-notes/${labels}`, `night-notes/${retry}`]);
      expect(await exists(join(project, ".nightshift"))).toBe(false);
    });

    it("keeps a record attached to a waiting message once its folder has moved", async () => {
      const session = (await (await call(app, CHAT_PATHS.sessions, { host: "claude", purpose: "plan", projectId: projectIdOf(project) })).json()) as ChatSessionSummary;
      const attached = (await (await call(app, CHAT_PATHS.attachments(session.id), { record: "receipt", path: RECEIPT })).json()) as ChatAttachment;
      const moved = await change("move", "night-notes", true);
      expect(moved.done, moved.said).toBe(true);
      const { queue } = (await (await call(app, CHAT_PATHS.queue(session.id), { op: QUEUE_OPS.add, text: "Read this.", attachments: [attached.id] })).json()) as QueueResponse;
      expect(queue.messages.map((message) => message.attachments)).toMatchObject([[{ id: attached.id, present: true, path: join(project, "night-notes", RECEIPT) }]]);
    });

    it("starts fresh in another folder and goes back to the records it left", async () => {
      const fresh = await change("fresh", "second", true);
      expect(fresh.done, fresh.said).toBe(true);
      expect(await listed()).toMatchObject({ state: "ready", records: { name: "second", before: [shown(join(project, ".nightshift"))] } });
      expect(await plans()).toEqual([]);

      const back = await change("use", shown(join(project, ".nightshift")), true);
      expect(back.done, back.said).toBe(true);
      expect(await listed()).toMatchObject({ state: "ready", records: { name: ".nightshift", before: [shown(join(project, "second"))] } });
      expect(await plans()).toEqual([`.nightshift/${labels}`, `.nightshift/${retry}`]);
    });

    it("names the earlier folder to go back to when the one in use since is not there, and no move to finish", async () => {
      expect((await change("fresh", "second", true)).done).toBe(true);
      await rm(join(project, "second"), { recursive: true });
      const first = shown(join(project, ".nightshift"));
      expect(await listed()).toMatchObject({ state: "records-gone", records: { folder: shown(join(project, "second")), before: [first], trouble: { kind: "gone", left: null } } });

      const back = await change("use", first, true);
      expect(back.done, back.said).toBe(true);
      expect(await listed()).toMatchObject({ state: "ready", records: { name: ".nightshift", before: [], trouble: null } });
    });

    it("names what speaks against a folder, for a page to word, and changes nothing", async () => {
      const own = await change("fresh", ".", false);
      expect(own).toMatchObject({ able: false, done: false, atWork: [], why: { key: "recordsNeedOwnFolder", values: { folder: shown(project) } } });
      const missing = await change("use", "not-there", true);
      expect(missing).toMatchObject({ able: false, done: false, why: { key: "recordsFolderMissing", values: { folder: shown(join(project, "not-there")) } } });
      expect((await change("move", "night-notes", false)).why).toBeNull();
    });

    it("names the shift at work that a change waits for, and leaves the records where they are", async () => {
      await writeFile(join(project, ".nightshift", AT_WORK), "");
      const refused = await change("move", "night-notes", true);
      expect(refused).toMatchObject({ able: false, done: false, atWork: ["tidy-logs"] });
      expect(refused.said).not.toBe("");
      expect(recordsOf(await listed()).name).toBe(".nightshift");
      expect(await exists(join(project, "night-notes"))).toBe(false);
    });
  });

  it("says which folder a clone's link leads to when it is not there, and sets that one up and no other", async () => {
    await mkdir(project, { recursive: true });
    await writeFile(join(project, LINK), "night-notes\n");
    await start();
    const before = await listed();
    expect(before.state).toBe("records-gone");
    expect(recordsOf(before)).toMatchObject({ folder: shown(join(project, "night-notes")), chosenBy: "link", trouble: { kind: "gone", left: null } });

    const answer = (await (await call(app, PROJECT_PATHS.setup, { projectId: projectIdOf(project) })).json()) as SetupResponse;
    expect(answer.done, answer.said).toBe(true);
    expect(answer.project).toMatchObject({ state: "ready", records: { name: "night-notes" } });
    expect(await exists(join(project, "night-notes", "state-version"))).toBe(true);
    expect(await exists(join(project, ".nightshift"))).toBe(false);
  });

  it("sets a project up with its records in the folder the setup screen names", async () => {
    await mkdir(project, { recursive: true });
    await start();
    const kept = join(root, "kept", "harbor");
    const answer = (await (await call(app, PROJECT_PATHS.setup, { projectId: projectIdOf(project), recordsFolder: "~/kept/harbor" })).json()) as SetupResponse;
    expect(answer.done, answer.said).toBe(true);
    expect(answer.project).toMatchObject({ state: "ready", records: { folder: shown(kept) } });
    expect(await exists(join(kept, "state-version"))).toBe(true);
    expect(await exists(join(project, ".nightshift"))).toBe(false);
  });

  it("uses the folder a link that came through Git leads to once the person accepts that folder", async () => {
    const outside = join(root, "shared", "harbor");
    await cp(join(harbor, ".nightshift"), outside, { recursive: true });
    await mkdir(project, { recursive: true });
    await writeFile(join(project, LINK), "../shared/harbor\n");
    await run("git", ["init", "-q"], { cwd: project });
    await run("git", ["add", LINK], { cwd: project });
    await start();
    const waiting = await listed();
    expect(waiting).toMatchObject({ state: "link-waits", records: { folder: shown(outside), trouble: { kind: "unaccepted" } } });

    const accept = (folder: string, headers: Record<string, string>) =>
      fetch(`${app.url}${PROJECT_PATHS.acceptLink}`, {
        method: "POST",
        headers: { [AUTH.headerName]: app.key, "content-type": "application/json", ...headers },
        body: JSON.stringify({ projectId: projectIdOf(project), folder }),
      });
    const byPerson = { [PERSON_CLICK_HEADER]: "1", "sec-fetch-site": "same-origin" };
    expect((await accept(shown(outside), {})).status).toBe(HTTP_STATUS.forbidden);
    // The link was changed since the person looked: what they said yes to is not what it leads to.
    expect((await accept(shown(join(root, "shared", "other")), byPerson)).status).toBe(HTTP_STATUS.conflict);
    expect((await listed()).state).toBe("link-waits");

    expect((await accept(shown(outside), byPerson)).status, app.log()).toBe(HTTP_STATUS.ok);
    expect(await listed()).toMatchObject({ state: "ready", records: { folder: shown(outside), trouble: null } });
  });

  it("tells an open screen when the folder a project waits for is there again", async () => {
    const [kept, aside] = [join(root, "kept", "harbor"), join(root, "kept", "aside")];
    await cp(join(harbor, ".nightshift"), aside, { recursive: true });
    await mkdir(project, { recursive: true });
    await writeFile(join(project, LINK), `${kept}\n`);
    await start();
    expect((await listed()).state).toBe("records-gone");
    const heard = await nextEvent(app, (event) => event.type === EVENT_TYPES.projectsChanged);
    let isBack = false;
    await heardOnceWritten(heard.event, async () => {
      if (isBack) await rename(kept, aside);
      await rename(aside, kept);
      isBack = true;
    });
    heard.close();
    expect((await listed()).state).toBe("ready");
  });
});
