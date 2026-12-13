import { execFile } from "node:child_process";
import { mkdir, readFile, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { promisify } from "node:util";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { AUTH } from "../contracts/api.js";
import type { PlanResponse } from "../contracts/plans.js";
import { ATTEMPT_PACES, LANE_STATES, VERDICT_STANDINGS } from "../contracts/runs.js";
import type { AttemptChoiceResponse, RunDetail, RunsResponse } from "../contracts/runs.js";
import { pluginRoot, projectIdOf, type RunningServer, startServer } from "./support/server.js";

const run = promisify(execFile);

const ITEM = `- [ ] **1. Speed up the export.** <!-- id: aa11 -->
  - Attempts: 3, in groups of 2
    - claude model opus
    - codex
  - Judge: person after coordinator
  - Verify: \`make bench\`
- [ ] **2. Tidy the logs.** <!-- id: bb22 -->
  - Verify: \`make test\`
`;
const PUNCH = `# Punch List — night\n\n## Items\n\n${ITEM}`;
const BASE = "01-speed-up-the-export-aa11";
/** The record two ended attempts left, as \`ns attempts judge\` writes it. */
const RECORD = `# Attempts at 1. Speed up the export

| Attempt | Worked by | Run | Branch | Commits | Ended | Its account |
| ---: | --- | --- | --- | ---: | --- | --- |
| 1 | claude model opus | night-attempt1-aa11 | shift/night-attempt1-aa11 | 3 | ended | attempts/attempt-1.md |
| 2 | codex | night-attempt2-aa11 | shift/night-attempt2-aa11 | 1 | ended | — |

### Verdict 1

- take: 1
- with: 
- by: the coordinator
- standing: recommended
- at: 2026-12-13 10:00 (UTC+04:00)

It passes the bench.
`;

describe("several attempts at one item, over HTTP", () => {
  let root: string;
  let app: RunningServer;
  let project: string;
  let projectId: string;
  let receipts: string;

  const send = (path: string, body?: unknown) =>
    fetch(`${app.url}${path}`, {
      method: body === undefined ? "GET" : "POST",
      headers: { [AUTH.headerName]: app.key, ...(body === undefined ? {} : { "content-type": "application/json" }) },
      ...(body === undefined ? {} : { body: JSON.stringify(body) }),
    });
  const detail = async (): Promise<RunDetail> => {
    const all = (await (await send(`/api/projects/${projectId}/runs`)).json()) as RunsResponse;
    const night = all.runs.find((candidate) => candidate.id.includes("night"));
    if (night === undefined) throw new Error("the run is not listed");
    return (await (await send(`/api/projects/${projectId}/runs/${night.id}`)).json()) as RunDetail;
  };

  beforeEach(async () => {
    root = await run("mktemp", ["-d", join(tmpdir(), "nightshift-attempts-XXXXXX")]).then((result) => result.stdout.trim());
    project = join(root, "work");
    const state = join(project, ".nightshift");
    receipts = join(state, "runs/night/receipts");
    await mkdir(join(receipts, BASE, "attempts"), { recursive: true });
    await mkdir(join(state, "runs/night/run"), { recursive: true });
    await mkdir(join(state, "staging/plans"), { recursive: true });
    await writeFile(join(state, "state-version"), "3\n");
    await writeFile(join(state, "rules.json"), await readFile(join(pluginRoot, "config/nightshift-rules-template.json")));
    await writeFile(join(state, "runs/night/punch-list.md"), PUNCH);
    await writeFile(join(state, "runs/night/run/.shift-armed"), "");
    await writeFile(join(receipts, `${BASE}.md`), "# 1. Speed up the export.\n\n## Progress\n\nTwo attempts ended.\n\n<!-- item: 1. Speed up the export. -->\n");
    await writeFile(join(receipts, BASE, "attempts.md"), RECORD);
    await writeFile(join(receipts, BASE, "attempts/attempt-1.md"), "# Attempt 1\n\nBuilt it with a cache.\n");
    await writeFile(join(state, "staging/plans/next.md"), `# Punch List — Next\n\n## Items\n\n${ITEM}`);
    const config = join(root, "config");
    await mkdir(join(config, "nightshift"), { recursive: true });
    await writeFile(join(config, "nightshift", "projects.md"), `${project}\n`);
    app = await startServer({ HOME: root, XDG_CONFIG_HOME: config, NIGHTSHIFT_PLUGIN_ROOT: pluginRoot });
    projectId = projectIdOf(project);
  });

  afterEach(async () => {
    await app.close();
    await run("rm", ["-rf", root]);
  });

  it("shows an item's lanes and verdicts on its run, and none for an item worked once", async () => {
    const night = await detail();
    expect(night.attempts).toHaveLength(1);
    const [attempts] = night.attempts;
    expect(attempts).toMatchObject({
      itemId: "aa11",
      count: 3,
      pace: ATTEMPT_PACES.groups,
      paceWords: "in groups of 2",
      judge: { person: true, coordinator: true, models: [] },
    });
    expect(attempts?.lanes).toEqual([
      { number: 1, seat: "claude model opus", state: LANE_STATES.ended, run: "night-attempt1-aa11", branch: "shift/night-attempt1-aa11", commits: "3", account: `.nightshift/runs/night/receipts/${BASE}/attempts/attempt-1.md` },
      { number: 2, seat: "codex", state: LANE_STATES.ended, run: "night-attempt2-aa11", branch: "shift/night-attempt2-aa11", commits: "1", account: null },
      // The third lane names no seat and has not started: the item's own worker takes it.
      { number: 3, seat: "", state: LANE_STATES.waiting, run: null, branch: "", commits: "", account: null },
    ]);
    expect(attempts?.verdicts).toEqual([{ take: 1, with: [], by: "the coordinator", standing: VERDICT_STANDINGS.recommended, at: "2026-12-13 10:00 (UTC+04:00)", why: "It passes the bench." }]);
  });

  it("records the person's choice, a combination included, and writes it into the receipt", async () => {
    const night = await detail();
    const path = `/api/projects/${projectId}/runs/${night.id}/items/aa11/attempts`;
    expect((await send(path, { take: 2 })).status).toBe(400);
    expect((await send(path, { take: 2, with: [2], why: "x" })).status).toBe(400);
    expect((await send(`/api/projects/${projectId}/runs/${night.id}/items/bb22/attempts`, { take: 1, why: "x" })).status).toBe(404);

    const chosen = await send(path, { take: 2, with: [1], why: "Two is simpler; keep the cache from one." });
    expect(chosen.status).toBe(200);
    const body = (await chosen.json()) as AttemptChoiceResponse;
    expect(body.attempts?.verdicts.at(-1)).toMatchObject({ take: 2, with: [1], by: "the person", standing: VERDICT_STANDINGS.chosen, why: "Two is simpler; keep the cache from one." });
    expect(body.attempts?.verdicts).toHaveLength(2);

    const receipt = await readFile(join(receipts, `${BASE}.md`), "utf8");
    expect(receipt).toContain("## Progress\n\nTwo attempts ended.\n\n## Attempts\n\nAttempt 2 with parts of 1 was taken, by the person, ");
    expect(receipt).toContain("Two is simpler; keep the cache from one.");
    expect(receipt).toContain(`[attempt 1](./${BASE}/attempts/attempt-1.md)`);
    expect(receipt).toContain("- Attempt 1 is recommended, by the coordinator, 2026-12-13 10:00 (UTC+04:00). It passes the bench.");
    expect(receipt.trimEnd().endsWith("<!-- item: 1. Speed up the export. -->")).toBe(true);
    // An attempt that was never made cannot be taken.
    expect((await send(path, { take: 3, why: "x" })).status).not.toBe(200);
  });

  it("marks a plan's item with its attempts, lanes and judge", async () => {
    const plan = (await (await send(`/api/projects/${projectId}/plans/next`)).json()) as PlanResponse;
    expect(plan.plan.items[0]?.attempts).toEqual({ count: 3, pace: ATTEMPT_PACES.groups, paceWords: "in groups of 2", lanes: ["claude model opus", "codex", ""], judge: "person after coordinator" });
    expect(plan.plan.items[1]?.attempts).toBeNull();
  });
});
