import { execFile } from "node:child_process";
import { readFile} from "node:fs/promises";
import { delimiter, join } from "node:path";
import { fileURLToPath } from "node:url";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import type { AgentInfo, AgentsOverview } from "../contracts/agents.js";
import { AGENT_PATHS, AGENT_REFUSALS } from "../contracts/agents.js";
import { AUTH, type ErrorBody } from "../contracts/api.js";
import type { ChatSessionSummary } from "../contracts/chat.js";
import { CHAT_PATHS } from "../contracts/chat.js";
import type { SchedulesResponse } from "../contracts/schedules.js";
import { SCHEDULE_PATHS } from "../contracts/schedules.js";
import { coreBinary, fakeCommand, personEnv, pluginRoot, removeFolder, startServer, systemPath, temporaryFolder, type RunningServer } from "./support/server.js";

const FAKE_CLAUDE = fileURLToPath(new URL("./support/fake-claude.mjs", import.meta.url));

const run = (file: string, args: readonly string[], env: Readonly<Record<string, string>>) =>
  new Promise<{ code: number; stdout: string }>((resolve) => {
    execFile(file, [...args], { env: personEnv(env), timeout: 60_000 }, (error, stdout) => {
      resolve({ code: error === null ? 0 : typeof error.code === "number" ? error.code : 1, stdout });
    });
  });

describe("agents, their connections and their models", () => {
  let root: string;
  let app: RunningServer | undefined;
  let env: Record<string, string>;
  let argsFile: string;
  let envFile: string;

  const api = async (method: string, path: string, body?: unknown) => {
    if (app === undefined) throw new Error("the server is not running");
    return fetch(`${app.url}${path}`, {
      method,
      headers: { [AUTH.headerName]: app.key, ...(body === undefined ? {} : { "content-type": "application/json" }) },
      ...(body === undefined ? {} : { body: JSON.stringify(body) }),
    });
  };
  const agentOf = async (host: string) => (await (await api("GET", AGENT_PATHS.agent(host))).json()) as AgentInfo;

  /** What the fake agent wrote once a conversation started it. */
  const written = async <T>(file: string): Promise<T> => {
    for (let tries = 0; tries < 250; tries += 1) {
      try {
        return JSON.parse(await readFile(file, "utf8")) as T;
      } catch {
        await new Promise((resolve) => setTimeout(resolve, 20));
      }
    }
    throw new Error(`the fake agent never wrote ${file}`);
  };

  /** Start a conversation on a seat and say one thing, so its agent starts. */
  const converse = async (seat: Record<string, string>): Promise<Response> => {
    const started = await api("POST", CHAT_PATHS.sessions, { purpose: "assistant", ...seat });
    if (started.status !== 200) return started;
    const session = (await started.json()) as ChatSessionSummary;
    return api("POST", CHAT_PATHS.messages(session.id), { text: "hello" });
  };

  const valueAfter = (args: readonly string[], flag: string): string | undefined => (args.includes(flag) ? args[args.indexOf(flag) + 1] : undefined);

  beforeEach(async () => {
    root = await temporaryFolder("nightshift-agents-");
    const bin = join(root, "bin");
    await fakeCommand(bin, "claude", FAKE_CLAUDE);
    argsFile = join(root, "agent-args.json");
    envFile = join(root, "agent-env.json");
    env = {
      HOME: root,
      XDG_CONFIG_HOME: join(root, "config"),
      // Only this folder's CLIs and the system's own tools: no agent of the computer the tests run on.
      PATH: [bin, systemPath].join(delimiter),
      NIGHTSHIFT_KEYCHAIN: "memory",
      NIGHTSHIFT_FAKE_AGENT_ARGS: argsFile,
      NIGHTSHIFT_FAKE_AGENT_ENV: envFile,
      NIGHTSHIFT_FAKE_AGENT_ENV_NAMES: "WORK_TOKEN,ANTHROPIC_API_KEY,CLAUDE_CODE_USE_BEDROCK,CLAUDE_CONFIG_DIR",
    };
  });

  afterEach(async () => {
    await app?.close();
    app = undefined;
    await removeFolder(root);
  });

  it("lists Claude Code's models from ns hosts, as text and as JSON", async () => {
    const text = await run(coreBinary(), ["hosts", "claude"], env);
    expect(text.code).toBe(0);
    const lines = text.stdout.split("\n");
    expect(lines).toContain("installed yes");
    expect(lines.filter((line) => line.startsWith("model "))).toEqual(["model opus default full-name claude-opus-9", "model fable[1m] full-name claude-fable-9"]);
    expect(lines).toContain("connection sign-in sign-in default");
    expect(lines).toContain("offers chat worker schedule");

    const json = JSON.parse((await run(coreBinary(), ["hosts", "--json", "claude"], env)).stdout) as AgentInfo;
    const signIn = json.connections.find((connection) => connection.id === "sign-in");
    expect(signIn?.provider).toBe("Anthropic");
    expect(signIn?.models.map((model) => [model.id, model.efforts])).toEqual([["opus", ["low", "high"]], ["fable[1m]", []]]);
    // A host whose CLI is not on this computer is listed as not installed, beside the one that is.
    const all = (await run(coreBinary(), ["hosts"], env)).stdout;
    expect(all).toContain("host codex\ncli codex\npath\ninstalled not installed");
  });

  it("shows an installed agent and its models when the app has no runtime, and starts a session on the model chosen", async () => {
    app = await startServer(env);
    const overview = (await (await api("GET", AGENT_PATHS.agents)).json()) as AgentsOverview;
    expect(overview.hosts).toEqual(expect.arrayContaining(["claude", "codex", "cursor", "antigravity"]));
    expect(overview.runtime.state).toBe("missing");
    expect(overview.titles.claude).toBe("Claude Code");

    const claude = await agentOf("claude");
    expect(claude).toMatchObject({ installed: true, version: "2.1.3", signedIn: "yes", defaultConnection: "sign-in", models: ["opus", "fable[1m]"] });
    expect(claude.plugin).toMatchObject({ state: "absent", installed: false });
    expect(claude.capabilities).toMatchObject({ chat: true, shift: true, chatEffort: "native" });
    expect(await agentOf("codex")).toMatchObject({ installed: false, version: null, models: [] });

    expect((await converse({ host: "claude", model: "fable[1m]", effort: "high" })).status).toBe(202);
    const args = await written<string[]>(argsFile);
    expect(valueAfter(args, "--model")).toBe("fable[1m]");
    expect(valueAfter(args, "--effort")).toBe("high");
    expect((await api("GET", CHAT_PATHS.sessions).then((response) => response.json() as Promise<{ sessions: ChatSessionSummary[] }>)).sessions[0]).toMatchObject({
      host: "claude",
      connection: null,
      model: "fable[1m]",
      effort: "high",
    });
  });

  it("keeps each connection's key to its own launches, and out of every answer and file", async () => {
    app = await startServer(env);
    const [first, second] = ["sk-ant-first-secret", "work-second-secret"];
    const refused = await api("PUT", AGENT_PATHS.connection("claude", "leaky"), { environment: { AWS_SECRET_ACCESS_KEY: "not-here" } });
    expect(refused.status).toBe(400);
    // A refusal names its reason for the page's own words, and keeps the same in English for logs and agents.
    const why = (await refused.json()) as ErrorBody & { reason?: string };
    expect(why.reason).toBe(AGENT_REFUSALS.settingCredential);
    expect(why.detail).toContain("keychain");
    const badKey = await api("PUT", AGENT_PATHS.key("claude"), { key: "short" });
    expect(badKey.status).toBe(400);
    expect(((await badKey.json()) as { reason?: string }).reason).toBe(AGENT_REFUSALS.keyShape);
    const noSuch = await api("PUT", AGENT_PATHS.model("claude", "nowhere", "opus"), { alias: "Big" });
    expect(((await noSuch.json()) as { reason?: string }).reason).toBe(AGENT_REFUSALS.unknownConnection);

    expect((await api("PUT", AGENT_PATHS.connection("claude", "work"), { provider: "Bedrock", keyVariable: "WORK_TOKEN", environment: { CLAUDE_CODE_USE_BEDROCK: "1" } })).status).toBe(200);
    expect((await api("PUT", AGENT_PATHS.model("claude", "work", "by-hand"), { alias: "Mine", contextWindow: 200000 })).status).toBe(200);
    expect((await api("PUT", AGENT_PATHS.key("claude"), { key: first })).status).toBe(200);
    const saved = await api("PUT", AGENT_PATHS.connectionKey("claude", "work"), { key: second });
    const text = await saved.text();
    expect(text).not.toContain(first);
    expect(text).not.toContain(second);
    const claude = JSON.parse(text) as AgentInfo;
    const work = claude.connections.find((connection) => connection.id === "work");
    expect(work).toMatchObject({ kind: "custom", provider: "Bedrock", hasKey: true, keyVariable: "WORK_TOKEN" });
    expect(work?.models.find((model) => model.id === "by-hand")).toMatchObject({ alias: "Mine", contextWindow: 200000, origin: "configured" });
    const kept = await readFile(join(root, "config", "nightshift", "agents.json"), "utf8");
    expect(kept).not.toContain(second);

    expect((await converse({ host: "claude", connection: "work", model: "by-hand" })).status).toBe(202);
    expect(await written<Record<string, string | null>>(envFile)).toEqual({ WORK_TOKEN: second, ANTHROPIC_API_KEY: null, CLAUDE_CODE_USE_BEDROCK: "1", CLAUDE_CONFIG_DIR: null });
    expect(valueAfter(await written<string[]>(argsFile), "--model")).toBe("by-hand");

    const unknown = await converse({ host: "claude", connection: "nowhere" });
    expect(unknown.status).toBe(400);
    expect(((await unknown.json()) as ErrorBody).detail).toContain("no connection called nowhere");
    const noChat = await converse({ host: "nobody" });
    expect(noChat.status).toBe(400);
  });

  it("runs an account in a settings folder of its own, without the agent's saved key, and refuses one for an agent with one sign-in", async () => {
    app = await startServer(env);
    expect((await api("PUT", AGENT_PATHS.key("claude"), { key: "sk-ant-first-secret" })).status).toBe(200);
    const saved = await api("PUT", AGENT_PATHS.connection("claude", "work"), { account: true, label: "Work" });
    expect(saved.status).toBe(200);
    const folder = join(root, "config", "nightshift", "accounts", "claude", "work");
    const work = ((await saved.json()) as AgentInfo).connections.find((connection) => connection.id === "work");
    expect(work).toMatchObject({ label: "Work", kind: "sign-in", account: { signInCommand: expect.stringContaining(folder) as string, plugin: { state: "absent", installable: true } } });
    expect(((await (await api("GET", AGENT_PATHS.agents)).json()) as AgentsOverview).labels).toEqual({ "claude/work": "Work" });

    expect((await converse({ host: "claude", connection: "work" })).status).toBe(202);
    expect(await written<Record<string, string | null>>(envFile)).toMatchObject({ CLAUDE_CONFIG_DIR: folder, ANTHROPIC_API_KEY: null });

    const refused = await api("PUT", AGENT_PATHS.connection("cursor", "work"), { account: true, label: "Work" });
    expect(refused.status).toBe(400);
    expect(((await refused.json()) as { reason?: string }).reason).toBe(AGENT_REFUSALS.oneAccount);
  });

  it("keeps a schedule's model and effort through saving, reopening and its launch, and refuses what its agent cannot apply", async () => {
    env = { ...env, NIGHTSHIFT_PLUGIN_ROOT: pluginRoot };
    app = await startServer(env);
    const person = { scope: "person" } as const;
    const daily = { name: "Morning check", cadence: "daily", time: "07:30", prompt: "Check the open pull requests." };

    const refused = await api("POST", SCHEDULE_PATHS.schedules, { target: person, fields: { ...daily, host: "antigravity", model: "gemini-high", effort: "high" } });
    expect(refused.status).toBe(400);
    expect(((await refused.json()) as ErrorBody).detail).toContain("takes no effort");
    const unattended = await api("POST", SCHEDULE_PATHS.schedules, { target: person, fields: { ...daily, host: "nobody" } });
    expect(unattended.status).toBe(400);

    expect((await api("POST", SCHEDULE_PATHS.schedules, { target: person, fields: { ...daily, host: "claude", model: "opus", effort: "high" } })).status).toBe(201);
    await app.close();
    app = await startServer(env);
    const { schedules } = (await (await api("GET", SCHEDULE_PATHS.schedules)).json()) as SchedulesResponse;
    expect(schedules).toHaveLength(1);
    const [schedule] = schedules;
    expect(schedule).toMatchObject({ host: "claude", model: "opus", effort: "high" });

    expect((await api("POST", SCHEDULE_PATHS.action("run"), { target: person, id: schedule?.id })).status).toBe(202);
    const args = await written<string[]>(argsFile);
    expect(valueAfter(args, "--model")).toBe("opus");
    expect(valueAfter(args, "--effort")).toBe("high");
  });
});
