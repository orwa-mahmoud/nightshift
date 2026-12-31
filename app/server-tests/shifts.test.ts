import { appendFile, cp, mkdir, readdir, readFile, readlink, writeFile } from "node:fs/promises";
import { join, relative, sep } from "node:path";
import { fileURLToPath } from "node:url";
import { afterEach, describe, expect, it } from "vitest";
import { AUTH, ERROR_CODES } from "../contracts/api.js";
import { PERSON_CLICK_HEADER } from "../contracts/delegation.js";
import { type AppEvent, EVENT_TYPES } from "../contracts/events.js";
import { SETTINGS_PATHS } from "../contracts/settings.js";
import type { RuleSettingsResponse } from "../contracts/plans.js";
import { DIFF_PROBLEMS, ITEM_SECTIONS, ITEM_STATES, SHIFT_ERROR_CODES, SHIFT_OUTCOMES, SHIFT_PATHS } from "../contracts/shifts.js";
import type { CommandOutput, ReceiptCommands, ReceiptDocument, ReviewResponse, ShiftActionReceipt, ShiftDetail, ShiftDiffResponse, ShiftsResponse } from "../contracts/shifts.js";
import type { TimelineEvent, TimelineResponse } from "../contracts/timeline.js";
import { followed, isPassing, nextEvent, nsChildEnv, nsExit, pluginRoot, projectIdOf, removeFolder, startServer, temporaryFolder, heardOnceWritten, type RunningServer } from "./support/server.js";
import { CONTRACT, ITEMS, readList, writeList } from "./support/lists.js";

const harbor = fileURLToPath(new URL("../fixtures/harbor", import.meta.url));

const headers = (app: RunningServer): Record<string, string> => ({
  [AUTH.headerName]: app.key,
  "content-type": "application/json",
});

const normalize = (text: string): string =>
  text
    .replace(/\d{4}-\d{2}-\d{2}[ T]\d{2}:\d{2}:\d{2}/g, "TIME")
    .replace(/\d{4}-\d{2}-\d{2} \d{2}:\d{2}/g, "TIME")
    .replace(/\b\d{10}\b/g, "EPOCH")
    // Working seconds sit after the two epochs and move with the clock between the two stops.
    .replace(/EPOCH EPOCH \d+/g, "EPOCH EPOCH WORK")
    // So do the receipt's spans up to the stop, a minute apart when the two stops straddle one.
    .replace(/\b\d+h(?: \d+m)?\b|\b\d+m\b/g, "SPAN")
    // An event's id is random, so the same event written twice carries two ids.
    .replace(/"id":"[a-z0-9]+"(?=,"at":)/g, '"id":"EVENT"');

/** The id at the end of a snag's file name is drawn anew for each file. */
const withoutSnagIds = (text: string): string => text.replace(/(snags\/[a-z0-9-]+)-[a-z0-9]{4}\.md/g, "$1-ID.md");

/** The digests of a log's lines, which hold the time each was written; the log itself is compared beside them. */
const OWN_LINES = "/.shift-log-own";
/** The timeline's picture is drawn to scale up to the stop, so two stops a second apart draw every place a little differently, and may name two minutes. */
const PICTURE = ".svg";
/** The record of a shift's contract and gates. The app begins it with its first view of the list; only a line that says who changed them is a change. */
const CONTRACT_RECORD = "contract-history.jsonl";
const changesOf = (record: string): string => record.split("\n").filter((line) => line !== "" && "by" in (JSON.parse(line) as object)).join("\n");
const contentOf = (path: string, text: string): string => {
  if (path.endsWith(OWN_LINES)) return text.replace(/^[0-9a-f]{16}$/gm, "DIGEST");
  return withoutSnagIds(normalize(path.endsWith(PICTURE) ? text.replace(/\d+\.\d{2}(?=")/g, "PLACE").replace(/(?<=–)\d{2}:\d{2}\b/g, "CLOCK") : text));
};

/** An event log is named by its writer and the computer that wrote it, which differ between the two runs. */
const normalizePath = (path: string): string => withoutSnagIds(path).replace(/(\/events\/[a-z]+)-[a-z0-9]+\.jsonl$/, "$1-MACHINE.jsonl");

const listing = async (root: string): Promise<[string, string][]> => {
  const out: [string, string][] = [];
  const walk = async (dir: string): Promise<void> => {
    for (const entry of await readdir(dir, { withFileTypes: true })) {
      // `.shift-log-own` is a digest of log lines with their times, which differ between two calls.
      // `.list-seen` and `.list-start` are the app's own view of a list it was asked to show.
      if ([".DS_Store", ".shift-log-own", ".list-seen", ".list-start"].includes(entry.name) || isPassing(entry.name)) continue;
      const abs = join(dir, entry.name);
      const path = normalizePath(relative(root, abs).split(sep).join("/"));
      if (entry.isSymbolicLink()) out.push([path, `symlink:${await readlink(abs)}`]);
      else if (entry.isDirectory()) await walk(abs);
      else if (entry.isFile()) {
        const text = await readFile(abs, "utf8");
        const kept = entry.name === CONTRACT_RECORD ? changesOf(text) : text;
        if (entry.name !== CONTRACT_RECORD || kept !== "") out.push([path, contentOf(path, kept)]);
      }
    }
  };
  await walk(root);
  return out.sort((left, right) => (left[0] < right[0] ? -1 : left[0] > right[0] ? 1 : 0));
};

const startListed = async (root: string, projectPath: string, envExtra: Record<string, string> = {}): Promise<RunningServer> => {
  const config = join(root, "config");
  await mkdir(join(config, "nightshift"), { recursive: true });
  const env = { HOME: root, XDG_CONFIG_HOME: config, ...envExtra };
  await writeFile(join(config, "nightshift", "projects.md"), `${projectPath}\n`);
  return startServer(env);
};

describe("runs over HTTP", () => {
  let root: string | undefined;
  let app: RunningServer | undefined;

  afterEach(async () => {
    await app?.close();
    if (root !== undefined) await removeFolder(root);
  });

  it("reviews a finished item over HTTP: a comment, an acceptance, and sending it back for the next shift", async () => {
    root = await temporaryFolder("nightshift-review-");
    const project = join(root, "harbor");
    await cp(harbor, project, { recursive: true });
    const server = await startListed(root, project, { NIGHTSHIFT_PLUGIN_ROOT: pluginRoot });
    app = server;
    const base = `${server.url}/api/projects/${projectIdOf(project)}/shifts/tidy-logs`;
    const act = (body: unknown) => fetch(`${base}/receipts/01-drop-empty-log-lines-t1dy/review`, { method: "POST", headers: headers(server), body: JSON.stringify(body) });
    const detail = async () => (await (await fetch(base, { headers: headers(server) })).json()) as ShiftDetail;
    expect((await detail()).reviews.find((review) => review.itemId === "t1dy")).toMatchObject({ standing: "waiting", open: 0, comments: [] });

    const commented = await act({ action: "comment", kind: "question", on: "Verification", text: "Was the sample two lines?", by: "Mina" });
    expect(commented.status).toBe(200);
    expect(((await commented.json()) as ReviewResponse).review).toMatchObject({ open: 1, comments: [{ kind: "question", by: "Mina", on: "Verification", open: true }] });
    expect((await act({ action: "accept", by: "Mina" })).status).toBe(200);
    const sentBack = await act({ action: "send-back", reason: "Blank lines at the end are still kept.", by: "Mina" });
    expect(sentBack.status).toBe(200);
    const review = (await detail()).reviews.find((candidate) => candidate.itemId === "t1dy");
    expect(review?.standing).toBe("sent-back");
    expect(review?.verdicts.map((verdict) => verdict.verdict)).toEqual(["accepted", "sent-back"]);
    // The record sits beside the receipt, and the revision is a draft of its own.
    const record = await readFile(join(project, ".nightshift/shifts/tidy-logs/receipts/01-drop-empty-log-lines-t1dy/review.md"), "utf8");
    expect(record).toContain("Was the sample two lines?");
    const drafts = join(project, ".nightshift/staging/drafts");
    const [revision] = (await readdir(drafts)).filter((name) => name.startsWith("revision-of-1-drop-empty-log-lines-"));
    const draft = await readFile(join(drafts, revision ?? ""), "utf8");
    expect(draft).toContain("# Revision of 1. Drop empty log lines\n");
    expect(draft).toContain("- Revises [item t1dy of shift tidy-logs](../../shifts/tidy-logs/receipts/01-drop-empty-log-lines-t1dy.md).");
    expect(draft).toContain("1. Blank lines at the end are still kept.");
    // An item still open has nothing to accept, and an action the route does not know is refused.
    expect((await fetch(`${base}/receipts/01-drop-empty-log-lines-t1dy/review`, { method: "POST", headers: headers(server), body: JSON.stringify({ action: "applaud" }) })).status).toBe(400);
  });

  it("names whoever reviews in the app as they set, with their computer", async () => {
    root = await temporaryFolder("nightshift-reviewer-");
    const project = join(root, "harbor");
    await cp(harbor, project, { recursive: true });
    const server = await startListed(root, project, { NIGHTSHIFT_PLUGIN_ROOT: pluginRoot });
    app = server;
    const named = await fetch(`${server.url}${SETTINGS_PATHS.person}`, { method: "PUT", headers: headers(server), body: JSON.stringify({ name: "Ada", computer: "laptop" }) });
    expect(named.status).toBe(200);
    const accepted = await fetch(`${server.url}/api/projects/${projectIdOf(project)}/shifts/tidy-logs/receipts/01-drop-empty-log-lines-t1dy/review`, { method: "POST", headers: headers(server), body: JSON.stringify({ action: "accept" }) });
    expect(((await accepted.json()) as ReviewResponse).review).toMatchObject({ verdicts: [{ verdict: "accepted", by: "Ada", computer: "laptop" }] });
  });

  it("lists what an item's host reported ran, and reads one command's output from its session on request", async () => {
    root = await temporaryFolder("nightshift-commands-");
    const project = join(root, "harbor");
    await cp(harbor, project, { recursive: true });
    const command = (id: string, at: number, outcome: string, call: string) =>
      JSON.stringify({ id, at, kind: "command", worker: "s1", item: "1. Drop empty log lines.", reason: "npm test", data: { tool: "Bash", shown: "npm test", scope: "", outcome, result: outcome === "failed" ? "1 failed" : "3 passed", call, bytes: 9 } });
    const events = join(project, ".nightshift/shifts/tidy-logs/runtime/events");
    await mkdir(events, { recursive: true });
    await writeFile(join(events, "session-s1-laptop.jsonl"), `${command("command-t1", 1796148100, "failed", "t1")}\n${command("command-t2", 1796148200, "passed", "t2")}\n`);
    const data = join(root, "data");
    await mkdir(join(data, "nightshift", "sessions"), { recursive: true });
    const transcript = join(root, "s1.jsonl");
    await writeFile(transcript, `${JSON.stringify({ type: "user", message: { content: [{ type: "tool_result", tool_use_id: "t2", content: "0123456789" }] } })}\n`);
    await writeFile(join(data, "nightshift", "sessions", "s1"), transcript);
    app = await startListed(root, project, { XDG_DATA_HOME: data });
    const base = `${app.url}/api/projects/${projectIdOf(project)}/shifts/tidy-logs`;

    const listed = await fetch(`${base}/receipts/01-drop-empty-log-lines-t1dy/commands`, { headers: headers(app) });
    expect(listed.status).toBe(200);
    const commands = (await listed.json()) as ReceiptCommands;
    expect(commands.groups).toHaveLength(1);
    expect(commands.groups[0]?.attempts.map((attempt) => [attempt.outcome, attempt.call])).toEqual([["failed", "t1"], ["passed", "t2"]]);

    const portion = await fetch(`${base}/commands/t2/output?offset=4&limit=3`, { headers: headers(app) });
    expect((await portion.json()) as CommandOutput).toEqual({ available: true, text: "456", offset: 4, total: 10, cutByHost: false });
    // The session keeps no result for the first call: its output is unavailable, never empty.
    const gone = await fetch(`${base}/commands/t1/output`, { headers: headers(app) });
    expect(((await gone.json()) as CommandOutput).available).toBe(false);
    // A call the run never made is not served, whatever a session holds.
    expect((await fetch(`${base}/commands/other/output`, { headers: headers(app) })).status).toBe(404);
    expect((await fetch(`${base}/commands/t2/output?limit=many`, { headers: headers(app) })).status).toBe(400);
  });

  it("leaves out the empty list setup creates, until it holds an item", async () => {
    root = await temporaryFolder("nightshift-runs-");
    const project = join(root, "harbor");
    await cp(harbor, project, { recursive: true });
    const empty = join(project, ".nightshift", "shifts", "2026-12-14");
    await mkdir(empty, { recursive: true });
    await writeList(empty, "# Punch List\n\n## Items\n\n");
    const server = await startListed(root, project);
    app = server;
    const ids = async () => ((await (await fetch(`${server.url}/api/projects/${projectIdOf(project)}/shifts`, { headers: headers(server) })).json()) as ShiftsResponse).shifts.map((run) => run.id);
    expect(await ids()).not.toContain("2026-12-14");
    expect(await ids()).toContain("tidy-logs");
    await writeList(empty, "# Punch List\n\n## Items\n\n- [ ] **1. Rename the export.** <!-- id: r3nm -->\n");
    expect(await ids()).toContain("2026-12-14");
  });

  it("returns the fixture run, its receipt and a finding", async () => {
    root = await temporaryFolder("nightshift-runs-");
    const project = join(root, "harbor");
    await cp(harbor, project, { recursive: true });
    app = await startListed(root, project);
    const projectId = projectIdOf(project);
    const list = await fetch(`${app.url}/api/projects/${projectId}/shifts`, { headers: headers(app) });
    expect(list.status).toBe(200);
    const listed = (await list.json()) as ShiftsResponse;
    expect(listed.shifts.find((run) => run.id === "tidy-logs")?.tokens).toEqual({
      input: 500,
      cacheWrite: 50,
      cacheRead: 1000,
      output: 200,
      reasoning: 20,
    });

    const detail = await fetch(`${app.url}/api/projects/${projectId}/shifts/tidy-logs`, { headers: headers(app) });
    expect(detail.status).toBe(200);
    const tidy = (await detail.json()) as ShiftDetail;
    expect(tidy.snags?.entries[0]?.text).toBe(
      "A blank log line was counted as an entry · a two-line sample · fixed in the tidy pass · 2026-12-01",
    );
    expect(tidy.items.map((item) => item.id)).toEqual(["t1dy", "r0un"]);
    // An item written as prose lists no criteria.
    expect(tidy.items.map((item) => item.criteria)).toEqual([[], []]);

    const receipt = await fetch(`${app.url}/api/projects/${projectId}/shifts/tidy-logs/receipts/01-drop-empty-log-lines-t1dy`, {
      headers: headers(app),
    });
    expect(receipt.status).toBe(200);
    expect(((await receipt.json()) as ReceiptDocument).markdown.startsWith("# 1. Drop empty log lines.")).toBe(true);

    const image = await fetch(`${app.url}/api/projects/${projectId}/shifts/tidy-logs/images/timeline.svg`, { headers: headers(app) });
    expect(image.status).toBe(200);
    expect(image.headers.get("content-type")).toBe("image/svg+xml");
    expect(image.headers.get("content-security-policy")).toContain("default-src 'none'");
    // It is drawn in the time zone of the computer that serves it; the file is from another one.
    const withoutClock = (svg: string) => svg.replace(/\b\d{2}:\d{2}\b/g, "");
    const drawnBefore = await readFile(join(harbor, ".nightshift/shifts/tidy-logs/receipts/timeline.svg"), "utf8");
    expect(withoutClock(await image.text())).toBe(withoutClock(drawnBefore));
    for (const refused of ["01-drop-empty-log-lines-t1dy.md", "..%2Frules.json", "%2E%2E/%2E%2E/rules.json", "missing.svg"]) {
      const response = await fetch(`${app.url}/api/projects/${projectId}/shifts/tidy-logs/images/${refused}`, { headers: headers(app) });
      expect(response.status, refused).toBe(404);
    }

    const filed = encodeURIComponent("export-notes~export-notes");
    const exported = (await (await fetch(`${app.url}/api/projects/${projectId}/shifts/${filed}`, { headers: headers(app) })).json()) as ShiftDetail;
    expect(exported.evidence.find((item) => item.id === "b-notes")?.kind).toBe("finding");

    const missing = await fetch(`${app.url}/api/projects/${projectId}/shifts/no-such-run`, { headers: headers(app) });
    expect(missing.status).toBe(404);
    const empty = await fetch(`${app.url}/api/projects/${projectId}/shifts/tidy-logs/messages`, {
      method: "POST",
      headers: headers(app),
      body: JSON.stringify({ text: " " }),
    });
    expect(empty.status).toBe(400);
    expect(await empty.json()).toEqual({ error: SHIFT_ERROR_CODES.invalidAction, detail: "text takes words, and cannot be empty" });
  });

  it("explains a diff Git cannot read in plain words, and logs Git's own report", async () => {
    root = await temporaryFolder("nightshift-runs-");
    const project = join(root, "harbor");
    await cp(harbor, project, { recursive: true });
    const active = await startListed(root, project);
    app = active;
    const filed = encodeURIComponent("export-notes~export-notes");
    const response = await fetch(`${active.url}/api/projects/${projectIdOf(project)}/shifts/${filed}/diff`, { headers: headers(active) });
    expect(response.status).toBe(200);
    const body = (await response.json()) as ShiftDiffResponse;
    expect(body.diff).toBeNull();
    expect(body.problem).toMatchObject({ kind: DIFF_PROBLEMS.unreadable, folder: project });
    await expect.poll(() => active.log()).toMatch(/fatal:/);
  });

  it("shows progress and receipts for an armed run with unnumbered items", async () => {
    root = await temporaryFolder("nightshift-runs-");
    const project = join(root, "harbor");
    await cp(harbor, project, { recursive: true });
    const shift = join(project, ".nightshift", "shifts", "tidy-logs");
    await writeList(shift, [
      "# Punch List — Tidy the logs",
      "## Contract",
      "- [ ] A checkbox outside the item section",
      "## Items",
      "- [x] **Drop empty log lines.** <!-- id: t1dy -->",
      "- [ ] Leave the running shift a note. <!-- id: r0un -->",
      "  - [ ] An item detail",
    ].join("\n"));
    const active = await startListed(root, project);
    app = active;
    const path = `${active.url}/api/projects/${projectIdOf(project)}/shifts/tidy-logs`;
    const read = async (): Promise<ShiftDetail> => {
      const response = await fetch(path, { headers: headers(active) });
      expect(response.status).toBe(200);
      return await response.json() as ShiftDetail;
    };

    const before = await read();
    expect(before).toMatchObject({ open: 1, ticked: 1, openItemId: "r0un" });
    expect(before.items).toMatchObject([
      { number: 1, id: "t1dy", title: "Drop empty log lines.", state: ITEM_STATES.ticked, closing: null, receiptId: "01-drop-empty-log-lines-t1dy", path: `.nightshift/shifts/tidy-logs/${ITEMS}/01-drop-empty-log-lines-t1dy.md`, criteria: [], builder: null },
      { number: 2, id: "r0un", title: "Leave the running shift a note.", state: ITEM_STATES.open, closing: null, receiptId: null, path: `.nightshift/shifts/tidy-logs/${ITEMS}/02-leave-the-running-shift-a-note-r0un.md`, criteria: [], sections: [{ part: ITEM_SECTIONS.what, name: null, text: "- [ ] An item detail" }], builder: null },
    ]);
    expect(before.punchList).toBe(`.nightshift/shifts/tidy-logs/${CONTRACT}`);
    const initial = await readList(shift);
    await writeList(shift, initial.replace("- [ ] **Leave the running shift", "- [x] **Leave the running shift"));
    expect(await read()).toMatchObject({ open: 0, ticked: 2, openItemId: null });

    const [title = "", ...rest] = initial.split("\n");
    await writeList(shift, [title, "- Review: codex", ...rest].join("\n").replace(/(- \[ \] \*\*Leave the running shift[^\n]*)/u, "$1\n  - Builder: cursor model grok\n  - Fallback: claude; codex"));
    const { planned, items } = await read();
    expect(planned?.roles).toEqual({ builder: null, review: [{ host: "codex" }], reviewing: null, reviewRounds: null, reviewMessage: null, fallback: [] });
    expect(planned?.items[1]).toEqual({ id: "r0un", builder: { host: "cursor", model: "grok" }, review: [], reviewing: null, reviewRounds: null, reviewMessage: null, fallback: [{ host: "claude" }, { host: "codex" }], competition: null });
    expect(items[1]?.sections?.map(({ part }) => part)).toEqual([ITEM_SECTIONS.what]);
  });

  it("tells a live subscriber when a run changes, and the next read has the change", async () => {
    root = await temporaryFolder("nightshift-runs-live-");
    const project = join(root, "harbor");
    await cp(harbor, project, { recursive: true });
    app = await startListed(root, project);
    const changed = ".nightshift/shifts/tidy-logs/runtime/shift-log.md";
    await followed(app, join(project, changed), changed);
    const stream = await nextEvent(
      app,
      (event) => event.type === EVENT_TYPES.recordsChanged && event.paths.includes(changed),
    );
    const line = "2026-12-06 06:00 (UTC+04:00) · note added during the run";
    await appendFile(join(project, changed), `\n${line}\n`);
    const event = await stream.event;
    stream.close();
    expect(event.type).toBe(EVENT_TYPES.recordsChanged);

    const detail = await fetch(`${app.url}/api/projects/${projectIdOf(project)}/shifts/tidy-logs`, { headers: headers(app) });
    const tidy = (await detail.json()) as ShiftDetail;
    expect(tidy.shiftLog?.lines).toContain(line);
  });

  it("returns the fixture shift's timeline in the order the records give", async () => {
    root = await temporaryFolder("nightshift-timeline-");
    const project = join(root, "harbor");
    await cp(harbor, project, { recursive: true });
    app = await startListed(root, project);
    const projectId = projectIdOf(project);
    const filed = encodeURIComponent("export-notes~export-notes");
    const response = await fetch(`${app.url}/api/projects/${projectId}/shifts/${filed}/timeline`, { headers: headers(app) });
    expect(response.status).toBe(200);
    const timeline = (await response.json()) as TimelineResponse;
    expect(timeline.shiftId).toBe("export-notes~export-notes");
    expect(timeline.events.map((event) => [event.kind, event.at, event.itemId])).toEqual([
      ["start", "2026-11-18T06:00:00+04:00", null],
      ["item-started", "2026-11-18T06:00:00+04:00", "w1ex"],
      ["item-finished", "2026-11-18T07:00:00+04:00", "w1ex"],
      ["decision-parked", "2026-11-18T07:05:00+04:00", "n2co"],
      ["item-started", "2026-11-18T07:10:00+04:00", "n2co"],
      ["usage-limit", "2026-11-18T07:10:00+04:00", null],
      ["agent-joined", "2026-11-18T07:12:00+04:00", "n2co"],
      ["revival", "2026-11-18T07:30:00+04:00", "n2co"],
      ["agent-ended", "2026-11-18T08:05:00+04:00", "n2co"],
      ["item-finished", "2026-11-18T08:15:00+04:00", "n2co"],
      ["clock-out", "2026-11-18T08:20:00+04:00", null],
    ]);
    const missing = await fetch(`${app.url}/api/projects/${projectId}/shifts/no-such-run/timeline`, { headers: headers(app) });
    expect(missing.status).toBe(404);
  });

  it("sends a record written mid-run to a live subscriber as the next timeline event", async () => {
    root = await temporaryFolder("nightshift-timeline-live-");
    const project = join(root, "harbor");
    await cp(harbor, project, { recursive: true });
    app = await startListed(root, project);
    const changed = ".nightshift/shifts/tidy-logs/runtime/shift-log.md";
    await followed(app, join(project, changed), changed);
    const stream = await nextEvent(app, (event) => event.type === EVENT_TYPES.timeline);
    const line = "2026-12-01 22:45 (UTC+04:00) · watchman: revival returned — the night continues";
    await appendFile(join(project, changed), `\n${line}\n`);
    const event = await stream.event;
    stream.close();
    expect(event.type).toBe(EVENT_TYPES.timeline);
    if (event.type !== EVENT_TYPES.timeline) return;
    const moment: TimelineEvent = event.event;
    expect(moment.kind).toBe("revival");
    expect(moment.at).toBe("2026-12-01T22:45:00+04:00");

    const timeline = (await (
      await fetch(`${app.url}/api/projects/${projectIdOf(project)}/shifts/tidy-logs/timeline`, { headers: headers(app) })
    ).json()) as TimelineResponse;
    expect(timeline.events.at(-1)).toMatchObject({ kind: "revival", at: "2026-12-01T22:45:00+04:00" });
  });

  it("counts the time of an agent that reported no session from when its worker began and ended, and in the shift's time too", async () => {
    root = await temporaryFolder("nightshift-agent-time-");
    const project = join(root, "harbor");
    await cp(harbor, project, { recursive: true });
    app = await startListed(root, project);
    const { url } = app;
    const auth = headers(app);
    const opened = async (): Promise<ShiftDetail> => (await (await fetch(`${url}/api/projects/${projectIdOf(project)}/shifts/tidy-logs`, { headers: auth })).json()) as ShiftDetail;
    const before = await opened();
    const agent = join(project, ".nightshift/shifts/tidy-logs/agents/builder-zz99/runtime");
    await mkdir(agent, { recursive: true });
    const first = "started=2026-12-01 20:00:00 (UTC+04:00)\nexit=0\nended=2026-12-01 20:10:00 +0400\n";
    // The second start has no end yet.
    const second = "started=2026-12-01 21:00:00 (UTC+04:00)\n";
    await writeFile(join(agent, "worker-result"), `host=codex\nmodel=gpt-5.6\n${first}${second}`);
    await expect.poll(async () => (await opened()).agents.find((each) => each.itemId === "zz99")?.time).toEqual({ workingSeconds: 600, pausedSeconds: 0 });
    expect((await opened()).time.workingSeconds).toBe(before.time.workingSeconds + 600);
  });

  it("tells a live subscriber of an allowance read in an agent's own folder, as it is written", async () => {
    root = await temporaryFolder("nightshift-timeline-records-");
    const project = join(root, "harbor");
    await cp(harbor, project, { recursive: true });
    const agent = ".nightshift/shifts/tidy-logs/agents/builder-bb22/runtime";
    await mkdir(join(project, agent), { recursive: true });
    app = await startListed(root, project);
    const log = ".nightshift/shifts/tidy-logs/runtime/shift-log.md";
    await followed(app, join(project, log), log);
    const heard = (name: string) => (event: AppEvent): boolean => event.type === EVENT_TYPES.recordsChanged && event.paths.some((path) => path.startsWith(`${agent}/${name}`));
    const [stream, noise] = [await nextEvent(app, heard("events")), await nextEvent(app, heard("worker-output"))];
    let isNoisy = false;
    void noise.event.then(() => { isNoisy = true; });
    await writeFile(join(project, agent, "worker-output.log"), "working\n");
    await mkdir(join(project, agent, "events"));
    const said = { id: "a1", at: 1796150700, kind: "allowance", worker: "session-1", data: { host: "codex", account: "0a1b2c3d4e5f6071", origin: "record", availability: "available", window: "five-hour", remainingPercent: 35.5, resetsAt: 1796160000 } };
    await heardOnceWritten(stream.event, () => writeFile(join(project, agent, "events/allowance-m1.jsonl"), `${JSON.stringify(said)}\n`));
    stream.close();
    noise.close();
    expect(isNoisy).toBe(false);

    const timeline = (await (await fetch(`${app.url}/api/projects/${projectIdOf(project)}/shifts/tidy-logs/timeline`, { headers: headers(app) })).json()) as TimelineResponse;
    expect(timeline.records).toEqual([
      { id: "a1", at: "2026-12-01T18:45:00+00:00", itemId: "bb22", role: "builder", number: null, kind: "allowance", reading: { host: "codex", connection: null, account: "0a1b2c3d4e5f6071", limit: "", window: "five-hour", remainingPercent: 35.5, resetsAt: "2026-12-01T21:20:00+00:00", availability: "available" } },
    ]);
  });
});

describe("run actions", () => {
  const roots: string[] = [];

  afterEach(async () => {
    await Promise.all(roots.splice(0).map((path) => removeFolder(path)));
  });

  const copies = async (): Promise<{ root: string; left: string; right: string }> => {
    const root = await temporaryFolder("nightshift-runs-act-");
    roots.push(root);
    const left = join(root, "left");
    const right = join(root, "right");
    await cp(harbor, left, { recursive: true });
    await cp(harbor, right, { recursive: true });
    return { root, left, right };
  };

  const acted = async (
    argsFor: (projectPath: string) => readonly string[],
    call: (app: RunningServer, projectId: string) => Promise<Response>,
    accept: (code: number) => boolean,
  ): Promise<void> => {
    const { root, left, right } = await copies();
    const direct = await nsExit(argsFor(left), { cwd: left, env: nsChildEnv() });
    const app = await startListed(root, right, { NIGHTSHIFT_PLUGIN_ROOT: pluginRoot });
    try {
      const response = await call(app, projectIdOf(right));
      expect(response.status).toBe(accept(direct.code) ? 200 : 409);
      // A stop answers before the shift's last figures are in its receipts.
      await expect.poll(() => listing(right), { timeout: 15_000 }).toEqual(await listing(left));
    } finally {
      await app.close();
    }
  };

  it("sends a message by the same ns verb, and the files match", async () => {
    const text = "Leave the next note in the shift log.";
    await acted(
      (projectPath) => ["send-message", "--project", projectPath, "--shift", "tidy-logs", "--text", text],
      (app, projectId) =>
        fetch(`${app.url}/api/projects/${projectId}/shifts/tidy-logs/messages`, {
          method: "POST",
          headers: headers(app),
          body: JSON.stringify({ text }),
        }),
      (code) => code === 0,
    );
  }, 60_000);

  it("stops a shift by the same ns verb, and the files match", async () => {
    const reason = "paused until morning";
    await acted(
      (projectPath) => ["stop-shift", "--project", projectPath, "--shift", "tidy-logs", "--reason", reason],
      async (app, projectId) => {
        const response = await fetch(`${app.url}/api/projects/${projectId}/shifts/tidy-logs/stop`, {
          method: "POST",
          headers: headers(app),
          body: JSON.stringify({ reason }),
        });
        if (response.status === 200) {
          expect(((await response.json()) as ShiftActionReceipt).outcome).toBe(SHIFT_OUTCOMES.stopped);
        }
        return response;
      },
      (code) => code === 0 || code === 2,
    );
  }, 60_000);

  it("reads a shift stopped with every item done as finished, not as paused", async () => {
    const { root, left } = await copies();
    const list = join(left, ".nightshift", "shifts", "tidy-logs");
    await writeList(list, (await readList(list)).replaceAll("- [ ]", "- [x]"));
    const app = await startListed(root, left, { NIGHTSHIFT_PLUGIN_ROOT: pluginRoot });
    const project = `${app.url}/api/projects/${projectIdOf(left)}`;
    try {
      const stopped = await fetch(`${project}/shifts/tidy-logs/stop`, { method: "POST", headers: headers(app), body: JSON.stringify({ reason: "enough" }) });
      expect(stopped.status).toBe(200);
      const shift = (await (await fetch(`${project}/shifts/tidy-logs`, { headers: headers(app) })).json()) as ShiftDetail;
      expect(shift.open).toBe(0);
      expect(shift.history?.finishedAt).toEqual(expect.any(String));
      expect(shift.history?.pauses.filter(({ to }) => to === null)).toEqual([]);
      const settings = (await (await fetch(`${project}/settings?shift=tidy-logs`, { headers: headers(app) })).json()) as RuleSettingsResponse;
      expect(settings.ended).toBe(true);
    } finally {
      await app.close();
    }
  }, 60_000);

  it("starts a plan by the same ns verb, and the files match", async () => {
    await acted(
      (projectPath) => ["start-shift", "--project", projectPath, "--plan", "label-the-folders", "--host", "claude"],
      (app, projectId) =>
        fetch(`${app.url}/api/projects/${projectId}/shifts`, {
          method: "POST",
          headers: headers(app),
          body: JSON.stringify({ plan: "label-the-folders", host: "claude" }),
        }),
      (code) => code === 0,
    );
  }, 90_000);

  it("refuses an action when the plugin is not installed, and writes nothing", async () => {
    const { root, right } = await copies();
    const before = await listing(right);
    const app = await startListed(root, right);
    try {
      const response = await fetch(`${app.url}/api/projects/${projectIdOf(right)}/shifts/tidy-logs/stop`, {
        method: "POST",
        headers: headers(app),
        body: "{}",
      });
      expect(response.status).toBe(409);
      expect(await response.json()).toEqual({ error: SHIFT_ERROR_CODES.pluginMissing });
      const edited = await fetch(`${app.url}/api/projects/${projectIdOf(right)}/plans/label-the-folders/edits`, {
        method: "POST",
        headers: headers(app),
        body: JSON.stringify({ op: "add", title: "Name the shelves.", what: "- One label each." }),
      });
      expect(await edited.json()).toEqual({ error: SHIFT_ERROR_CODES.pluginMissing });
      expect(edited.status).toBe(409);
      expect(await listing(right)).toEqual(before);
    } finally {
      await app.close();
    }
  });

  it("names the plugin copy it found and cannot run, instead of saying none is installed", async () => {
    const { root, right } = await copies();
    const empty = join(root, "no-plugin-there");
    const app = await startListed(root, right, { NIGHTSHIFT_PLUGIN_ROOT: empty });
    try {
      const response = await fetch(`${app.url}/api/projects/${projectIdOf(right)}/shifts/tidy-logs/stop`, {
        method: "POST",
        headers: headers(app),
        body: "{}",
      });
      expect(response.status).toBe(409);
      expect(await response.json()).toMatchObject({ error: ERROR_CODES.nsRefused, words: { key: "copyNoRuntime", values: { path: empty } } });
    } finally {
      await app.close();
    }
  });
});

describe("a paused shift marked and deleted over HTTP", () => {
  const roots: string[] = [];
  const byPerson = { [PERSON_CLICK_HEADER]: "1", "sec-fetch-site": "same-origin" };
  const LIST = `# Punch List — night

## Shift contract

Work it.

## Items

- [x] **1. One.** <!-- id: aa11 -->
- [ ] **2. Two.** <!-- id: bb22 -->
- [ ] **3. Three.** <!-- id: cc33 -->
`;

  afterEach(async () => {
    await Promise.all(roots.splice(0).map((path) => removeFolder(path)));
  });

  it("marks an item, lists the delete and deletes the shift as the commands do", async () => {
    const root = await temporaryFolder("nightshift-paused-http-");
    roots.push(root);
    const left = join(root, "left");
    const right = join(root, "right");
    const plant = async (project: string): Promise<void> => {
      const records = join(project, ".nightshift");
      await mkdir(join(records, "shifts", "night", "runtime"), { recursive: true });
      await writeFile(join(records, "state-version"), "5\n");
      await writeFile(join(records, "rules.json"), await readFile(join(pluginRoot, "config/nightshift-rules-template.json"), "utf8"));
      await writeList(join(records, "shifts", "night"), LIST);
      await writeFile(join(records, "shifts", "night", "STOP"), "lunch\n");
    };
    await plant(left);
    await plant(right);

    const config = join(root, "config");
    await mkdir(join(config, "nightshift"), { recursive: true });
    await writeFile(join(config, "nightshift", "projects.md"), `${right}\n`);
    const app = await startServer({ HOME: root, XDG_CONFIG_HOME: config, NIGHTSHIFT_PLUGIN_ROOT: pluginRoot });
    try {
      const marked = await nsExit(["tick", "--project", left, "--shift", "night", "--already-done", "bb22"], { cwd: left, env: nsChildEnv() });
      expect(marked.code).toBe(0);
      const markedHttp = await fetch(`${app.url}${SHIFT_PATHS.itemAlreadyDone.replace(":projectId", projectIdOf(right)).replace(":shiftId", "night").replace(":itemId", "bb22")}`, {
        method: "POST",
        headers: { [AUTH.headerName]: app.key, "content-type": "application/json", ...byPerson },
        body: "{}",
      });
      expect(markedHttp.status).toBe(200);
      expect(await listing(left)).toEqual(await listing(right));

      const previewed = await nsExit(["delete-shift", "--project", left, "--shift", "night", "--check"], { cwd: left, env: nsChildEnv() });
      expect(previewed.code).toBe(0);
      const previewHttp = await fetch(`${app.url}${SHIFT_PATHS.deletePreview.replace(":projectId", projectIdOf(right)).replace(":shiftId", "night")}`, {
        headers: { [AUTH.headerName]: app.key },
      });
      expect(previewHttp.status).toBe(200);
      expect(await previewHttp.json()).toMatchObject({ name: "night" });

      const deleted = await nsExit(["delete-shift", "--project", left, "--shift", "night", "--name", "night"], { cwd: left, env: nsChildEnv() });
      expect(deleted.code).toBe(0);
      const deletedHttp = await fetch(`${app.url}${SHIFT_PATHS.deleteShift.replace(":projectId", projectIdOf(right)).replace(":shiftId", "night")}`, {
        method: "POST",
        headers: { [AUTH.headerName]: app.key, "content-type": "application/json", ...byPerson },
        body: JSON.stringify({ name: "night" }),
      });
      expect(deletedHttp.status).toBe(200);
      expect(await listing(left)).toEqual(await listing(right));
    } finally {
      await app.close();
    }
  });
});
