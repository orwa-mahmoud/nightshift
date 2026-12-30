import { cp, readFile, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { AGENT_PATHS, type AgentInfo } from "../contracts/agents.js";
import { AUTH } from "../contracts/api.js";
import { CHAT_PATHS, type SessionDetail } from "../contracts/chat.js";
import type { CouncilDetail } from "../contracts/council.js";
import { COUNCIL_PATHS } from "../contracts/council.js";
import { fakeAgentPath, fakeCommand, pluginRoot, projectIdOf, registerProjects, removeFolder, startServer, temporaryFolder, type RunningServer } from "./support/server.js";

const harbor = fileURLToPath(new URL("../fixtures/harbor", import.meta.url));
const FAKE_CLAUDE = fileURLToPath(new URL("./support/fake-claude.mjs", import.meta.url));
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
    root = await temporaryFolder("nightshift-council-");
    const script = join(root, "script.json");
    // Two participants on the same agent: two first answers, then two answers to the exchange.
    await writeFile(script, JSON.stringify([reply("Use SQLite."), reply("Use Postgres."), reply("Still SQLite.\nPosition: kept"), reply("SQLite after all.\nPosition: changed")]));
    project = join(root, "harbor");
    await cp(harbor, project, { recursive: true });
    const config = await registerProjects(root, [project]);
    app = await startServer({ HOME: root, XDG_CONFIG_HOME: config, NIGHTSHIFT_PLUGIN_ROOT: pluginRoot, NIGHTSHIFT_FAKE_AGENT_SCRIPT: script, ...(await fakeAgentPath(join(root, "bin"), "claude", join(root, "args.json"))) });
  });

  afterEach(async () => {
    await app.close();
    await removeFolder(root);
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
    const record = await readFile(join(project, ".nightshift", "plans", "label-the-folders", "plan-record.md"), "utf8");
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

  it("says a round was stopped, asks nobody again for it, and goes on with the next message", async () => {
    const goOn = join(root, "go-on");
    // Stopped before its agent had begun, the round leaves this first turn to the next message.
    await writeFile(join(root, "script.json"), JSON.stringify([[{ fake: "wait", file: goOn }, ...reply("SQLite.")], reply("SQLite.")]));
    const started = await send(COUNCIL_PATHS.councils, { projectId: projectIdOf(project), planKey: "label-the-folders", participants: [{ host: "claude", label: "Ana" }] });
    const { council } = (await started.json()) as CouncilDetail;
    await send(COUNCIL_PATHS.messages(council.id), { text: "Which store?" });
    expect((await detailOf(council.id)).council.busy).toBe(true);
    // A second press of the same button is the same stop.
    expect((await send(COUNCIL_PATHS.stop(council.id), {})).status).toBe(204);
    expect((await send(COUNCIL_PATHS.stop(council.id), {})).status).toBe(204);
    expect((await settled(council.id)).entries.map(({ kind }) => kind)).toEqual(["asked", "stopped"]);
    await writeFile(goOn, "");
    await send(COUNCIL_PATHS.messages(council.id), { text: "And now?" });
    expect((await settled(council.id)).entries.map(({ kind }) => kind)).toEqual(["asked", "stopped", "asked", "answered"]);
  });

  it("names a participant by its place, never by its agent or model, and tells no participant what another runs on", async () => {
    await fakeCommand(join(root, "bin"), "claude", FAKE_CLAUDE);
    const read = async <T>(path: string) => (await (await fetch(`${app.url}${path}`, { headers: headers() })).json()) as T;
    const agent = await read<AgentInfo>(AGENT_PATHS.agent("claude"));
    const model = agent.connections.flatMap((connection) => connection.models).find(({ label }) => label === "Opus 9")?.id;
    const seat = { host: "claude", model };
    const started = await send(COUNCIL_PATHS.councils, { projectId: projectIdOf(project), planKey: "label-the-folders", participants: [seat, seat] });
    const { council, participants } = (await started.json()) as CouncilDetail;
    expect(participants.map(({ label }) => label)).toEqual(["Participant 1", "Participant 2"]);
    const [first] = participants;
    const titleOf = async () => (await read<SessionDetail>(CHAT_PATHS.session(first?.sessionId ?? ""))).session.title;
    expect(await titleOf()).toBe(`harbor: ${council.title} · Participant 1`);
    expect((await send(COUNCIL_PATHS.participant(council.id, first?.id ?? ""), { label: "Ana" }, "PATCH")).status).toBe(204);
    await send(COUNCIL_PATHS.messages(council.id), { text: "Which store?" });
    await settled(council.id);
    expect(await titleOf()).toBe(`harbor: ${council.title} · Ana`);
    for (const { sessionId } of participants) {
      const { entries } = await read<SessionDetail>(CHAT_PATHS.session(sessionId));
      const told = entries.flatMap((entry) => (entry.kind === "message" && entry.role === "person" ? [entry.text] : [])).join("\n");
      expect(told).toContain("Everyone has answered.");
      expect(told).not.toMatch(/claude|opus/i);
    }
  });
});
