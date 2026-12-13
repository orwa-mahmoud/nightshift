import { cp, mkdir, mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { AUTH } from "../contracts/api.js";
import type { CouncilDetail } from "../contracts/council.js";
import { COUNCIL_PATHS } from "../contracts/council.js";
import { fakeAgentPath, pluginRoot, projectIdOf, type RunningServer, startServer } from "./support/server.js";

const harbor = fileURLToPath(new URL("../fixtures/harbor", import.meta.url));
const END = { type: "result", subtype: "success", is_error: false, result: "" };
const reply = (text: string) => [{ type: "system", subtype: "init", session_id: "host-1" }, { type: "assistant", message: { content: [{ type: "text", text }] } }, END];

describe("a planning council over HTTP", () => {
  let root: string;
  let project: string;
  let app: RunningServer;
  const headers = () => ({ [AUTH.headerName]: app.key, "content-type": "application/json" });
  const send = (path: string, body: unknown, method = "POST") => fetch(`${app.url}${path}`, { method, headers: headers(), body: JSON.stringify(body) });
  const detailOf = async (id: string) => (await (await fetch(`${app.url}${COUNCIL_PATHS.council(id)}`, { headers: headers() })).json()) as CouncilDetail;
  const settled = async (id: string): Promise<CouncilDetail> => {
    const deadline = Date.now() + 15_000;
    while (Date.now() < deadline) {
      const detail = await detailOf(id);
      if (!detail.council.busy) return detail;
      await new Promise((resolve) => setTimeout(resolve, 25));
    }
    throw new Error("the council's round never ended");
  };

  beforeEach(async () => {
    root = await mkdtemp(join(tmpdir(), "nightshift-council-"));
    const script = join(root, "script.json");
    // Two participants on the same agent: two first answers, then two answers to the exchange.
    await writeFile(script, JSON.stringify([reply("Use SQLite."), reply("Use Postgres."), reply("Still SQLite.\nPosition: kept"), reply("SQLite after all.\nPosition: changed")]));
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

  it("starts on a waiting plan, asks both participants, keeps every answer and records the owner's decision on the plan's record", async () => {
    const started = await send(COUNCIL_PATHS.councils, {
      projectId: projectIdOf(project),
      planKey: "label-the-folders",
      participants: [{ host: "claude", label: "Ana" }, { host: "claude", label: "Bo" }],
      settings: { verifying: { mode: "off", count: 0, verifiers: [] } },
    });
    expect(started.status).toBe(201);
    const council = (await started.json()) as CouncilDetail;
    expect(council.participants.map((p) => [p.label, p.edits])).toEqual([["Ana", true], ["Bo", false]]);
    expect(council.settings.independentFirst).toBe(true);
    expect(council.planRevision).toMatch(/^[0-9a-f]{12}\.[0-9a-f]{12}\.[0-9a-f]{12}$/);

    const asked = await send(COUNCIL_PATHS.messages(council.council.id), { text: "Which store?" });
    expect(asked.status).toBe(202);
    const { question } = (await asked.json()) as { question: number };
    const done = await settled(council.council.id);
    const answered = done.entries.filter((e) => e.kind === "answered");
    expect(answered.filter((e) => e.independent)).toHaveLength(2);
    expect(answered.filter((e) => !e.independent)).toHaveLength(2);

    const decision = await send(COUNCIL_PATHS.decisions(council.council.id), { question, text: "SQLite." });
    expect(decision.status, app.log()).toBe(204);
    const record = await readFile(join(project, ".nightshift", "staging", "records", "label-the-folders.md"), "utf8");
    const decided = record.split("\n").find((line) => line.startsWith("- decided ·"));
    expect(decided).toContain("Which store?");
    expect(decided).toContain("decided: SQLite.");

    // A name that is nobody is refused, and a wrong setting is named.
    expect((await send(COUNCIL_PATHS.messages(council.council.id), { text: "@Nobody look" })).status).toBe(400);
    const wrong = await send(COUNCIL_PATHS.council(council.council.id), { pace: "fast" }, "PATCH");
    expect(wrong.status).toBe(400);
    expect(((await wrong.json()) as { detail: string }).detail).toContain("pace");
    // One leaves; it stays in the record.
    expect((await fetch(`${app.url}${COUNCIL_PATHS.participant(council.council.id, council.participants[1]?.id ?? "")}`, { method: "DELETE", headers: headers() })).status).toBe(204);
    const after = await detailOf(council.council.id);
    expect(after.participants[1]?.state).toBe("left");
    expect(after.entries.some((e) => e.kind === "left")).toBe(true);
  });
});
