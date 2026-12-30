import { mkdir, readFile, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import type { PlanResponse } from "../contracts/plans.js";
import { AGENT_VERDICTS, COMPETITION_PACES, CANDIDATE_STATES, VERDICT_STANDINGS } from "../contracts/shifts.js";
import type { CandidateChoiceResponse, ShiftDetail, ShiftsResponse } from "../contracts/shifts.js";
import { call, pluginRoot, projectIdOf, registerProjects, removeFolder, startServer, temporaryFolder, type RunningServer } from "./support/server.js";
import { writeList } from "./support/lists.js";

const ITEM = `- [ ] **1. Speed up the export.** <!-- id: aa11 -->
  - Candidates: 3, in groups of 2
    - claude model opus
    - codex
  - Judge: person after coordinator
  - Verify: \`make bench\`
- [ ] **2. Tidy the logs.** <!-- id: bb22 -->
  - Verify: \`make test\`
`;
const PUNCH = `# Punch List — night\n\n## Items\n\n${ITEM}`;
const BASE = "01-speed-up-the-export-aa11";
/** The record two built candidates left, as \`ns competition judge\` writes it. */
const RECORD = `# Competition for 1. Speed up the export

| Candidate | Built by | Agent | Branch | Commits | Ended | Its account |
| ---: | --- | --- | --- | ---: | --- | --- |
| 1 | claude model opus | night-builder1-aa11 | shift/night-builder1-aa11 | 3 | ended | candidates/candidate-1.md |
| 2 | codex | night-builder2-aa11 | shift/night-builder2-aa11 | 1 | ended | — |

### Verdict 1

- take: 1
- with: 
- by: the coordinator
- standing: recommended
- at: 2026-12-13 10:00 (UTC+04:00)

It passes the bench.
`;

describe("a competition at one item, over HTTP", () => {
  let root: string;
  let app: RunningServer;
  let project: string;
  let projectId: string;
  let receipts: string;

  const send = (path: string, body?: unknown) =>
    call(app, path, body);
  const detail = async (): Promise<ShiftDetail> => {
    const all = (await (await send(`/api/projects/${projectId}/shifts`)).json()) as ShiftsResponse;
    const night = all.shifts.find((candidate) => candidate.id.includes("night"));
    if (night === undefined) throw new Error("the run is not listed");
    return (await (await send(`/api/projects/${projectId}/shifts/${night.id}`)).json()) as ShiftDetail;
  };

  beforeEach(async () => {
    root = await temporaryFolder("nightshift-attempts-");
    project = join(root, "work");
    const state = join(project, ".nightshift");
    receipts = join(state, "shifts/night/receipts");
    await mkdir(join(receipts, BASE, "candidates"), { recursive: true });
    await mkdir(join(state, "shifts/night/runtime"), { recursive: true });
    await mkdir(join(state, "plans/next"), { recursive: true });
    await writeFile(join(state, "state-version"), "5\n");
    await writeFile(join(state, "rules.json"), await readFile(join(pluginRoot, "config/nightshift-rules-template.json")));
    await writeList(join(state, "shifts/night"), PUNCH);
    await writeFile(join(state, "shifts/night/runtime/.shift-armed"), "");
    await writeFile(join(receipts, `${BASE}.md`), "# 1. Speed up the export.\n\n## Progress\n\nTwo candidates built.\n\n<!-- item: 1. Speed up the export. -->\n");
    await writeFile(join(receipts, BASE, "competition.md"), RECORD);
    await writeFile(join(receipts, BASE, "candidates/candidate-1.md"), "# Candidate 1\n\nBuilt it with a cache.\n");
    await writeList(join(state, "plans/next"), `# Punch List — Next\n\n## Items\n\n${ITEM}`);
    const config = await registerProjects(root, [project]);
    app = await startServer({ HOME: root, XDG_CONFIG_HOME: config, NIGHTSHIFT_PLUGIN_ROOT: pluginRoot });
    projectId = projectIdOf(project);
  });

  afterEach(async () => {
    await app.close();
    await removeFolder(root);
  });

  it("shows an item's lanes and verdicts on its run, and none for an item worked once", async () => {
    const night = await detail();
    expect(night.competitions).toHaveLength(1);
    const [attempts] = night.competitions;
    expect(attempts).toMatchObject({
      itemId: "aa11",
      count: 3,
      pace: COMPETITION_PACES.groups,
      paceWords: "in groups of 2",
      judge: { person: true, coordinator: true, models: [] },
    });
    expect(attempts?.candidates).toEqual([
      { number: 1, seat: "claude model opus", state: CANDIDATE_STATES.ended, agent: "night-builder1-aa11", branch: "shift/night-builder1-aa11", commits: "3", account: `.nightshift/shifts/night/receipts/${BASE}/candidates/candidate-1.md` },
      { number: 2, seat: "codex", state: CANDIDATE_STATES.ended, agent: "night-builder2-aa11", branch: "shift/night-builder2-aa11", commits: "1", account: null },
      // The third lane names no seat and has not started: the item's own worker takes it.
      { number: 3, seat: "", state: CANDIDATE_STATES.waiting, agent: null, branch: "", commits: "", account: null },
    ]);
    expect(attempts?.verdicts).toEqual([{ take: 1, with: [], by: "the coordinator", standing: VERDICT_STANDINGS.recommended, at: "2026-12-13 10:00 (UTC+04:00)", why: "It passes the bench." }]);
  });

  it("gives the reviews other agents made of an item, with what became of each finding", async () => {
    const reviews = join(receipts, BASE, "reviews");
    await mkdir(reviews, { recursive: true });
    await writeFile(join(reviews, "review-1.md"), "# Review 1 of 1. Speed up the export.\n\n- Reviewer: codex\n- Verdict: changes requested · 2026-12-13 11:00 (UTC+04:00)\n\n## Findings\n\n- [x] 1. serious · It drops the last row · fixed, as review 2 read it\n- [x] 2. minor · A long name · set aside by the Coordinator: the export needs it\n- [ ] 3. minor · No test for an empty file\n");
    await writeFile(join(reviews, "review-2.md"), "# Review 2 of 1. Speed up the export.\n\n- Reviewer: codex\n\n## Findings\n");
    const night = await detail();
    expect(night.agentReviews).toEqual([
      { itemId: "aa11", number: 1, path: `.nightshift/shifts/night/receipts/${BASE}/reviews/review-1.md`, reviewer: "codex", round: 1, turn: 1, verdict: AGENT_VERDICTS.changesRequested, at: "2026-12-13 11:00 (UTC+04:00)", unread: [], findings: [
        { number: 1, serious: true, text: "It drops the last row", settled: true, fixedIn: 2, setAside: null },
        { number: 2, serious: false, text: "A long name", settled: true, fixedIn: null, setAside: "the export needs it" },
        { number: 3, serious: false, text: "No test for an empty file", settled: false, fixedIn: null, setAside: null },
      ] },
      { itemId: "aa11", number: 2, path: `.nightshift/shifts/night/receipts/${BASE}/reviews/review-2.md`, reviewer: "codex", round: 2, turn: 1, verdict: null, at: "", findings: [], unread: [] },
    ]);
  });

  it("records the person's choice, a combination included, and writes it into the receipt", async () => {
    const night = await detail();
    const path = `/api/projects/${projectId}/shifts/${night.id}/items/aa11/competition`;
    expect((await send(path, { take: 2 })).status).toBe(400);
    expect((await send(path, { take: 2, with: [2], why: "x" })).status).toBe(400);
    expect((await send(`/api/projects/${projectId}/shifts/${night.id}/items/bb22/competition`, { take: 1, why: "x" })).status).toBe(404);

    const chosen = await send(path, { take: 2, with: [1], why: "Two is simpler; keep the cache from one." });
    expect(chosen.status).toBe(200);
    const body = (await chosen.json()) as CandidateChoiceResponse;
    expect(body.competition?.verdicts.at(-1)).toMatchObject({ take: 2, with: [1], by: "the person", standing: VERDICT_STANDINGS.chosen, why: "Two is simpler; keep the cache from one." });
    expect(body.competition?.verdicts).toHaveLength(2);

    const receipt = await readFile(join(receipts, `${BASE}.md`), "utf8");
    expect(receipt).toContain("## Progress\n\nTwo candidates built.\n\n## Competition\n\nCandidate 2 with parts of 1 was taken, by the person, ");
    expect(receipt).toContain("Two is simpler; keep the cache from one.");
    expect(receipt).toContain(`[candidate 1](./${BASE}/candidates/candidate-1.md)`);
    expect(receipt).toContain("- Candidate 1 is recommended, by the coordinator, 2026-12-13 10:00 (UTC+04:00). It passes the bench.");
    expect(receipt.trimEnd().endsWith("<!-- item: 1. Speed up the export. -->")).toBe(true);
    // An attempt that was never made cannot be taken.
    expect((await send(path, { take: 3, why: "x" })).status).not.toBe(200);
  });

  it("marks a plan's item with its attempts, lanes and judge", async () => {
    const plan = (await (await send(`/api/projects/${projectId}/plans/next`)).json()) as PlanResponse;
    expect(plan.plan.items[0]?.competition).toEqual({ count: 3, pace: COMPETITION_PACES.groups, groupSize: 2, paceWords: "in groups of 2", candidates: [{ host: "claude", model: "opus" }, { host: "codex" }, null], judge: { person: true, coordinator: true, agents: [] }, strategy: "coordinator", unworkable: null });
    expect(plan.plan.items[1]?.competition).toBeNull();
  });
});
