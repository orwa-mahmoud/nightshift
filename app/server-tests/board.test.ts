import { cp, mkdir, mkdtemp, readdir, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { AUTH, HTTP_STATUS } from "../contracts/api.js";
import type { BoardChange, BoardDetail, BoardRefusal } from "../contracts/board.js";
import { BOARD_ERROR_CODES, BOARD_PATHS, PLAN_CHANGE_KINDS } from "../contracts/board.js";
import type { CouncilDetail } from "../contracts/council.js";
import { COUNCIL_PATHS } from "../contracts/council.js";
import { PERSON_CLICK_HEADER } from "../contracts/delegation.js";
import { fakeAgentPath, pluginRoot, projectIdOf, type RunningServer, startServer } from "./support/server.js";

const harbor = fileURLToPath(new URL("../fixtures/harbor", import.meta.url));
const PLAN = "label-the-folders";
const END = { type: "result", subtype: "success", is_error: false, result: "" };
const reply = (text: string) => [{ type: "system", subtype: "init", session_id: "host-1" }, { type: "assistant", message: { content: [{ type: "text", text }] } }, END];
/** What a browser adds to a request the person clicked on the app's own page. */
const BY_PERSON = { [PERSON_CLICK_HEADER]: "1", "sec-fetch-site": "same-origin" } as const;

/** A change without the board revision, which each request takes from the board as it stands. */
type Unrevised = BoardChange extends infer C ? (C extends BoardChange ? Omit<C, "boardRevision"> : never) : never;

describe("a plan's proposal board over HTTP", () => {
  let root: string;
  let project: string;
  let app: RunningServer;
  const planFile = () => join(project, ".nightshift", "staging", "plans", `${PLAN}.md`);
  const boardPath = () => BOARD_PATHS.board.replace(":projectId", projectIdOf(project)).replace(":planKey", PLAN);
  const headers = (extra: Record<string, string> = {}) => ({ [AUTH.headerName]: app.key, "content-type": "application/json", ...extra });
  const read = async () => (await (await fetch(`${app.url}${boardPath()}`, { headers: headers() })).json()) as BoardDetail;
  const post = (change: BoardChange, extra: Record<string, string> = {}) =>
    fetch(`${app.url}${boardPath()}`, { method: "POST", headers: headers(extra), body: JSON.stringify(change) });
  const change = async (unrevised: Unrevised, extra: Record<string, string> = {}) =>
    post({ ...unrevised, boardRevision: (await read()).revision }, extra);
  const made = async (unrevised: Unrevised, extra: Record<string, string> = {}) => {
    const answer = await change(unrevised, extra);
    expect(answer.status, app.log()).toBe(HTTP_STATUS.ok);
    return (await answer.json()) as BoardDetail;
  };
  const settled = async (): Promise<BoardDetail> => {
    const deadline = Date.now() + 15_000;
    while (Date.now() < deadline) {
      const board = await read();
      if (board.proposals.every((p) => p.routes.every((r) => r.waiting.length === 0))) return board;
      await new Promise((resolve) => setTimeout(resolve, 25));
    }
    throw new Error("a route never ended");
  };
  const runs = async () => (await readdir(join(project, ".nightshift", "runs"), { withFileTypes: true })).filter((e) => e.isDirectory()).map((e) => e.name);

  beforeEach(async () => {
    root = await mkdtemp(join(tmpdir(), "nightshift-board-"));
    const script = join(root, "script.json");
    await writeFile(script, JSON.stringify([reply("Looks right.\nHolds: yes"), reply("It misses the PDF export.\nHolds: no"), reply(""), reply("")]));
    project = join(root, "harbor");
    await cp(harbor, project, { recursive: true });
    const config = join(root, "config");
    await mkdir(join(config, "nightshift"), { recursive: true });
    await writeFile(join(config, "nightshift", "projects.md"), `${project}\n`);
    app = await startServer({ HOME: root, XDG_CONFIG_HOME: config, NIGHTSHIFT_PLUGIN_ROOT: pluginRoot, NIGHTSHIFT_FAKE_AGENT_SCRIPT: script, ...(await fakeAgentPath(join(root, "bin"), "claude", join(root, "args.json"))) });
  });

  afterEach(async () => {
    await app.close();
    await rm(root, { recursive: true, force: true });
  });

  it("routes a proposal to the council, writes it into the plan, and explains a dispatch its Start refused", async () => {
    const started = await fetch(`${app.url}${COUNCIL_PATHS.councils}`, {
      method: "POST",
      headers: headers(),
      body: JSON.stringify({ projectId: projectIdOf(project), planKey: PLAN, participants: [{ host: "claude", label: "Ana" }, { host: "claude", label: "Bo" }], settings: { verifying: { mode: "off", count: 0, verifiers: [] } } }),
    });
    expect(started.status, app.log()).toBe(HTTP_STATUS.created);
    const council = (await started.json()) as CouncilDetail;

    const fresh = await read();
    expect(fresh).toMatchObject({ revision: 0, councilId: council.council.id, proposals: [], approved: null, dispatched: null });
    expect(fresh.workflow).toEqual(["propose", "review", "revise", "approve", "dispatch"]);
    expect(fresh.planRevision).toBe(council.planRevision);
    expect(fresh.sequence.order.map((s) => s.itemId)).toEqual(["f1nm", "s2kp"]);

    const added = await made({ op: "add", title: "Export a PDF", text: "Write a PDF beside each file.\nVerify: a note becomes a PDF.", scope: "idea" });
    const id = added.proposals[0]?.id ?? "";
    // The same change sent again from the revision it was made on is refused with the board as it stands.
    const stale = await post({ op: "add", title: "Export a PDF", text: "again", scope: "idea", boardRevision: 0 });
    expect(stale.status).toBe(HTTP_STATUS.conflict);
    const refusal = (await stale.json()) as BoardRefusal;
    expect(refusal.error).toBe(BOARD_ERROR_CODES.boardChanged);
    expect(refusal.board.proposals).toHaveLength(1);

    await made({ op: "route", id, stage: "review", to: ["Ana", "Bo"], mode: "independent" });
    const reviewed = (await settled()).proposals[0];
    expect(reviewed?.responses.map((r) => r.agrees).sort()).toEqual([false, true]);
    expect(reviewed?.disagreement).toBe(true);

    const accepted = await made({ op: "accept", id, planRevision: (await read()).planRevision ?? "" });
    const written = await readFile(planFile(), "utf8");
    expect(written).toContain("<!-- id: f1nm -->");
    expect(written).toContain("<!-- id: s2kp -->");
    const item = accepted.proposals[0]?.itemId ?? "";
    expect(written).toContain(`- [ ] **3. Export a PDF.** <!-- id: ${item} -->\n  - Write a PDF beside each file.\n  - Verify: a note becomes a PDF.\n`);
    expect(accepted.proposals[0]).toMatchObject({ state: "accepted", acceptedRevision: accepted.planRevision, saved: { holds: true, missing: [] } });

    await made({ op: "approve", planRevision: accepted.planRevision ?? "" });
    // An edit after the approval: the dispatch names what changed and starts nothing.
    await writeFile(planFile(), written.replace("in lower case", "in lower case, trimmed"));
    const outdated = await change({ op: "dispatch", planRevision: (await read()).planRevision ?? "", host: "claude" }, BY_PERSON);
    expect(outdated.status).toBe(HTTP_STATUS.conflict);
    const changed = (await outdated.json()) as BoardRefusal;
    expect(changed.error).toBe(BOARD_ERROR_CODES.approvalOutdated);
    if (changed.error === BOARD_ERROR_CODES.approvalOutdated) {
      expect(changed.changes).toEqual([{ kind: PLAN_CHANGE_KINDS.edited, itemId: "f1nm", title: "1. Name each file from its title." }]);
    }
    const before = await runs();

    await made({ op: "approve", planRevision: (await read()).planRevision ?? "" });
    // Without the person's click, and with no delegation, a dispatch is refused.
    const unclicked = await change({ op: "dispatch", planRevision: (await read()).planRevision ?? "", host: "claude" });
    expect(unclicked.status).toBe(HTTP_STATUS.forbidden);
    expect(((await unclicked.json()) as BoardRefusal).error).toBe(BOARD_ERROR_CODES.notAuthorized);
    expect(await runs()).toEqual(before);

    // The fixture records no usable place to work in, so the plan's own Start refuses it: the
    // board keeps the failure, explained, and the plan and its discussion stay where they were.
    const dispatch = { op: "dispatch", planRevision: (await read()).planRevision ?? "", host: "claude" } as const;
    const sent = await made(dispatch, BY_PERSON);
    expect(sent.dispatched).toMatchObject({ revision: sent.approved?.revision, run: null });
    expect(sent.dispatched?.failure).toContain("ns start-run refused");
    const kept = await read();
    expect(kept.planRevision).toBe(sent.approved?.revision);
    expect(kept.proposals[0]?.responses).toHaveLength(2);
    // A failed dispatch started nothing, so trying again tries the Start again.
    const retried = await made(dispatch, BY_PERSON);
    expect(retried.revision).toBeGreaterThan(sent.revision);
    expect(app.log().split("did not start").length - 1).toBe(2);
  }, 120_000);
});
