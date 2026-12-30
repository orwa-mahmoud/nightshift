import { execFile } from "node:child_process";
import { mkdir, readdir, readFile, rm, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { promisify } from "node:util";
import { fileURLToPath } from "node:url";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { AUTH } from "../contracts/api.js";
import { type Decision, DECIDED_BY, DECISION_HOW, DECISION_QUERY, DECISION_STATES } from "../contracts/plans.js";
import type { TimelineResponse } from "../contracts/timeline.js";
import { projectIdOf, registerProjects, removeFolder, startServer, temporaryFolder, type RunningServer } from "./support/server.js";
import { writeList } from "./support/lists.js";

const run = promisify(execFile);
const repo = fileURLToPath(new URL("../..", import.meta.url));
const template = join(repo, "plugins/nightshift/config/nightshift-rules-template.json");

interface Parked {
  readonly id: string;
  readonly kind?: string;
  readonly status: string;
  readonly run: string;
  readonly title: string;
  readonly text?: string;
  readonly by?: string;
  readonly computer?: string;
  readonly created?: string;
  readonly answered?: string;
}

const record = (r: Parked): string =>
  `---\nkind: ${r.kind ?? "decision"}\nid: ${r.id}\nrun: ${r.run}\nitem: aa11\nstatus: ${r.status}\nby: ${r.by ?? ""}\ncomputer: ${r.computer ?? ""}\ncreated: ${r.created ?? "2026-12-01 02:00 (UTC+04:00)"}\nanswered: ${r.answered ?? ""}\n---\n\n# ${r.title}\n\n${r.text ?? "The question, its default and how to undo it."}\n`;

/** The audit run: one decision answered with words after its time, and two notices written as ignored decisions. */
const AUDIT: readonly Parked[] = [
  { id: "own1", status: "answered", run: "audit", title: "Make the breaking changes now", by: "Mina", computer: "laptop", answered: "2026-12-02 09:30 (UTC+04:00) — owner: do all eight in this run", created: "2026-12-01 03:00 (UTC+04:00)" },
  { id: "not1", status: "ignored", run: "audit", title: "[notice] 2026-12-01 04:10 — the shift session stopped at a usage limit" },
  { id: "not2", status: "ignored", run: "audit", title: "[notice] 2026-12-01 05:10 — the watchman revived the shift" },
];

/** A filed run: five approvals, one of them with no time, a notice of the newer form, and a decision ignored on purpose. */
const FILED: readonly Parked[] = [
  ...["apr1", "apr2", "apr3", "apr4"].map((id, index) => ({ id, status: "approved", run: "export", title: `Keep choice ${String(index + 1)}`, by: "Mina", answered: `2026-11-1${String(index + 1)} 08:00 (UTC+04:00)`, created: `2026-11-1${String(index)} 02:00 (UTC+04:00)` })),
  { id: "apr5", status: "approved", run: "export", title: "Keep the old index", by: "Sam", computer: "desk", answered: "", created: "2026-11-15 02:00 (UTC+04:00)" },
  { id: "not3", kind: "notice", status: "open", run: "export", title: "The shift was revived" },
  { id: "ign1", status: "ignored", run: "export", title: "Rename the export column", by: "Sam", computer: "laptop", answered: "2026-11-16 10:00 (UTC+04:00)", created: "2026-11-15 03:00 (UTC+04:00)" },
  { id: "dat1", status: "rejected", run: "export", title: "2026-11-12 03:00", text: "**Drop the legacy flag** in the exporter.\n\nDefault: keep it.", by: "Sam", answered: "2026-11-16 11:00 (UTC+04:00)", created: "2026-11-12 03:00 (UTC+04:00)" },
];

const PUNCH = "# Punch List — Night\n\n## Items\n\n- [x] **1. Work this.** <!-- id: aa11 -->\n";

const workspace = async (root: string): Promise<string> => {
  const project = join(root, "harbor");
  const state = join(project, ".nightshift");
  const audit = join(state, "shifts/audit");
  const filed = join(state, "archive/2026-11-18");
  for (const [dir, records] of [[audit, AUDIT], [filed, FILED]] as const) {
    await mkdir(join(dir, "inbox/decisions"), { recursive: true });
    await writeList(dir, PUNCH);
    for (const r of records) await writeFile(join(dir, "inbox/decisions", `a-decision-${r.id}.md`), record(r));
  }
  await writeFile(join(state, "state-version"), "5\n");
  await writeFile(join(state, "rules.json"), await readFile(template));
  await run("git", ["init", "-q"], { cwd: project });
  return project;
};

describe("decisions in every state over HTTP", () => {
  let root: string;
  let project: string;
  let id: string;
  let app: RunningServer;
  const get = async <T>(path: string): Promise<T> => {
    const response = await fetch(`${app.url}${path}`, { headers: { [AUTH.headerName]: app.key } });
    expect(response.status, path).toBe(200);
    return (await response.json()) as T;
  };
  const decisions = async (query: Readonly<Partial<Record<keyof typeof DECISION_QUERY, string>>> = {}): Promise<Decision[]> => {
    const params = new URLSearchParams();
    for (const [name, value] of Object.entries(query)) params.set(DECISION_QUERY[name as keyof typeof DECISION_QUERY], value);
    return (await get<{ decisions: Decision[] }>(`/api/projects/${id}/decisions?${params.toString()}`)).decisions;
  };
  const ids = (found: readonly Decision[]): string[] => found.map((decision) => decision.id);

  beforeEach(async () => {
    root = await temporaryFolder("nightshift-decisions-");
    project = await workspace(root);
    id = projectIdOf(project);
    const config = await registerProjects(root, [project]);
    app = await startServer({ HOME: root, XDG_CONFIG_HOME: config, XDG_DATA_HOME: join(root, "data") });
  });

  afterEach(async () => {
    await app.close();
    await removeFolder(root);
  });

  it("counts a run's real decisions once, by their state, and keeps its notices apart", async () => {
    const all = await decisions();
    const audit = all.filter((decision) => decision.shift === "audit");
    expect(ids(audit.filter((decision) => !decision.notice))).toEqual(["own1"]);
    expect(ids(audit.filter((decision) => decision.notice)).sort()).toEqual(["not1", "not2"]);
    const own = audit.find((decision) => decision.id === "own1");
    expect(own).toMatchObject({ state: DECISION_STATES.answered, answeredAt: "2026-12-02 09:30 (UTC+04:00)", answer: "owner: do all eight in this run", by: "Mina", computer: "laptop", archived: false });
    const timeline = await get<TimelineResponse>(`/api/projects/${id}/shifts/audit/timeline`);
    expect(timeline.decisions).toEqual({ parked: 1, answered: 1 });
    // The answer has a moment on the timeline, read from the time at the start of its field.
    expect(timeline.events.filter((event) => event.kind === "decision-answered").map((event) => event.decisionId)).toEqual(["own1"]);
    expect(timeline.events.some((event) => event.decisionId === "not1" || event.decisionId === "not2")).toBe(false);
  });

  it("shows every decision of every state, live and filed, with none open", async () => {
    const real = await decisions({ kind: "decision" });
    expect(ids(real).sort()).toEqual(["apr1", "apr2", "apr3", "apr4", "apr5", "dat1", "ign1", "own1"]);
    expect(await decisions({ kind: "decision", state: DECISION_STATES.open })).toEqual([]);
    expect(ids(await decisions({ kind: "decision", state: DECISION_STATES.approved })).sort()).toEqual(["apr1", "apr2", "apr3", "apr4", "apr5"]);
    expect(real.filter((decision) => decision.archived)).toHaveLength(7);
    // An approval whose record gives no time is still approved, with no time invented for it.
    expect(real.find((decision) => decision.id === "apr5")).toMatchObject({ state: DECISION_STATES.approved, answeredAt: "", answered: "" });
    // A decision ignored on purpose is a decision; a notice of either form is not.
    expect(real.find((decision) => decision.id === "ign1")?.state).toBe(DECISION_STATES.ignored);
    expect(ids(await decisions({ kind: "notice" })).sort()).toEqual(["not1", "not2", "not3"]);
    // A title that is only a date reads as the first line of its text.
    expect(real.find((decision) => decision.id === "dat1")?.title).toBe("Drop the legacy flag** in the exporter.".replace("**", ""));
  });

  it("filters by run, state, person and day, finds words, and sorts as asked", async () => {
    expect(ids(await decisions({ shift: "audit", kind: "decision" }))).toEqual(["own1"]);
    // Sam counts once, whichever computer each answer came from.
    expect(ids(await decisions({ by: "Sam", sort: "parked" }))).toEqual(["dat1", "apr5", "ign1"]);
    expect(ids(await decisions({ state: `${DECISION_STATES.ignored},${DECISION_STATES.rejected}`, kind: "decision", sort: "answered" }))).toEqual(["ign1", "dat1"]);
    expect(ids(await decisions({ answeredFrom: "2026-11-12", answeredTo: "2026-11-13" }))).toEqual(["apr2", "apr3"]);
    expect(ids(await decisions({ parkedFrom: "2026-12-01", kind: "decision" }))).toEqual(["own1"]);
    expect(ids(await decisions({ words: "legacy flag" }))).toEqual(["dat1"]);
    expect(ids(await decisions({ words: "all eight" }))).toEqual(["own1"]);
    expect(ids(await decisions({ kind: "decision", sort: "title", order: "desc" })).slice(0, 2)).toEqual(["ign1", "own1"]);
    const refused = await fetch(`${app.url}/api/projects/${id}/decisions?state=maybe`, { headers: { [AUTH.headerName]: app.key } });
    expect(refused.status).toBe(400);
  });

  it("names who decided, leaves an older record without it, and filters the ones an agent made", async () => {
    const older = (await decisions({ kind: "decision" })).find((decision) => decision.id === "own1");
    expect(older?.decidedBy ?? null).toBeNull();
    const dir = join(project, ".nightshift/shifts/audit/inbox/decisions");
    await writeFile(
      join(dir, "a-decision-agt1.md"),
      "---\nkind: decision\nid: agt1\nrun: audit\nitem: aa11\nstatus: open\ndecided-by: agent\nhow: nobody-asked\nrecorded-by: Claude Code (Opus 5.6)\ncreated: 2026-12-04 02:00 (UTC+04:00)\n---\n\n# Which store\n\nDefault: Postgres.\n",
    );
    await writeFile(
      join(dir, "a-decision-per1.md"),
      "---\nkind: decision\nid: per1\nrun: audit\nitem: aa11\nstatus: answered\ndecided-by: person\nhow: asked\nrecorded-by: Claude Code (Opus 5.6)\nfor: Mina\nby: Mina\ncreated: 2026-12-04 03:00 (UTC+04:00)\nanswered: 2026-12-04 03:00 (UTC+04:00)\n---\n\n# Keep the name\n",
    );
    const agent = await decisions({ decidedBy: DECIDED_BY.agent, kind: "decision" });
    expect(ids(agent)).toEqual(["agt1"]);
    expect(agent[0]).toMatchObject({
      decidedBy: DECIDED_BY.agent,
      how: DECISION_HOW.nobodyAsked,
      recordedBy: "Claude Code (Opus 5.6)",
    });
    expect(ids(await decisions({ decidedBy: DECIDED_BY.person, kind: "decision" }))).toEqual(["per1"]);
    const refused = await fetch(`${app.url}/api/projects/${id}/decisions?decidedBy=maybe`, { headers: { [AUTH.headerName]: app.key } });
    expect(refused.status).toBe(400);
  });

  it("answers the same from an index deleted and built again, and after a record changes", async () => {
    const queries = [{}, { kind: "decision", sort: "answered", order: "desc" }, { words: "export" }, { by: "Mina" }] as const;
    const before = await Promise.all(queries.map((query) => decisions(query)));
    const timeline = await get<TimelineResponse>(`/api/projects/${id}/shifts/audit/timeline`);
    const index = join(root, "data", "nightshift", "index");
    const files = await readdir(index);
    expect(files.some((name) => name.endsWith(".db"))).toBe(true);
    await rm(index, { recursive: true });
    expect(await Promise.all(queries.map((query) => decisions(query)))).toEqual(before);
    // Nothing is kept only in the index: the run's timeline and counts read the same without it.
    expect(await get<TimelineResponse>(`/api/projects/${id}/shifts/audit/timeline`)).toEqual(timeline);
    // A record answered on disk, as `ns decide` or a person's editor writes it, is read again.
    const file = join(project, ".nightshift/archive/2026-11-18/inbox/decisions/a-decision-apr5.md");
    await writeFile(file, (await readFile(file, "utf8")).replace("status: approved", "status: rejected"));
    expect((await decisions({ state: DECISION_STATES.rejected })).map((decision) => decision.id).sort()).toEqual(["apr5", "dat1"]);
  });
});
