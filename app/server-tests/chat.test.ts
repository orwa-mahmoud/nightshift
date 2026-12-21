import { join } from "node:path";
import { Client } from "@modelcontextprotocol/sdk/client/index.js";
import { StreamableHTTPClientTransport } from "@modelcontextprotocol/sdk/client/streamableHttp.js";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { API_PATHS, AUTH, ERROR_CODES } from "../contracts/api.js";
import type { Receipt } from "../contracts/catalog.js";
import { CATALOG_TOOLS, LOOK_UP_TOOLS } from "../contracts/catalog.js";
import type { ChatSessionSummary } from "../contracts/chat.js";
import { CHAT_PATHS } from "../contracts/chat.js";
import type { AppEvent } from "../contracts/events.js";
import { claudeMcpOf, fakeAgentPath, removeFolder, startServer, temporaryFolder, type RunningServer } from "./support/server.js";

/** Reads the live stream as the screen would, keeping every event. */
const openStream = async (app: RunningServer) => {
  const response = await fetch(`${app.url}${API_PATHS.events}`, { headers: { [AUTH.headerName]: app.key } });
  const reader: ReadableStreamDefaultReader<Uint8Array> | undefined = response.body?.getReader();
  if (reader === undefined) throw new Error("the live stream has no body");
  const events: AppEvent[] = [];
  let buffer = "";
  const reading = new AbortController();
  void (async () => {
    const decoder = new TextDecoder();
    while (!reading.signal.aborted) {
      const { value, done } = await reader.read();
      if (done) break;
      buffer += decoder.decode(value, { stream: true });
      const blocks = buffer.split("\n\n");
      buffer = blocks.pop() ?? "";
      for (const block of blocks) {
        const data = block.split("\n").find((line) => line.startsWith("data: "));
        if (data !== undefined) events.push(JSON.parse(data.slice(6)) as AppEvent);
      }
    }
  })();
  const waitFor = async <T>(pick: (event: AppEvent) => T | undefined): Promise<T> => {
    const deadline = Date.now() + 5_000;
    while (Date.now() < deadline) {
      for (const event of events) {
        const found = pick(event);
        if (found !== undefined) return found;
      }
      await new Promise((resolve) => setTimeout(resolve, 20));
    }
    throw new Error("the expected event never arrived");
  };
  return { waitFor, close: () => {
      reading.abort();
      void reader.cancel();
    } };
};

/** What a conversation's agent is offered, whatever the screen shows. */
const AGENT_TOOLS = [...Object.values(CATALOG_TOOLS), ...Object.values(LOOK_UP_TOOLS), "permission"].sort();

describe("a session's MCP endpoint", () => {
  let root: string;
  let app: RunningServer;
  let argsFile: string;
  const call = (path: string, body: unknown) =>
    fetch(`${app.url}${path}`, {
      method: path === CHAT_PATHS.catalogEntries ? "PUT" : "POST",
      headers: { [AUTH.headerName]: app.key, "content-type": "application/json" },
      body: JSON.stringify(body),
    });

  beforeEach(async () => {
    root = await temporaryFolder("nightshift-chat-");
    argsFile = join(root, "agent-args.json");
    const env = { HOME: root, XDG_CONFIG_HOME: join(root, "config"), ...(await fakeAgentPath(join(root, "bin"), "claude", argsFile)) };
    app = await startServer(env);
  });

  afterEach(async () => {
    await app.close();
    await removeFolder(root);
  });

  it("asks the person through the permission tool and runs the screen's actions for the agent", async () => {
    const stream = await openStream(app);
    const descriptor = {
      key: "dock.move",
      kind: "preference",
      description: "Move the dock.",
      arguments: { type: "object", properties: { side: { type: "string", enum: ["left", "right"], description: "edge" } }, required: ["side"], additionalProperties: false },
    };
    expect((await call(CHAT_PATHS.catalogEntries, { screenId: "screen-1", descriptors: [descriptor] })).status).toBe(204);
    const session = (await (await call(CHAT_PATHS.sessions, { host: "claude", purpose: "assistant" })).json()) as ChatSessionSummary;
    expect((await call(CHAT_PATHS.messages(session.id), { text: "hello" })).status).toBe(202);
    const launched = { mcp: await claudeMcpOf(argsFile) };

    const outsider = new Client({ name: "outsider", version: "1" });
    await expect(
      outsider.connect(new StreamableHTTPClientTransport(new URL(launched.mcp.url), { requestInit: { headers: { Authorization: "Bearer wrong" } } })),
    ).rejects.toThrow();

    const client = new Client({ name: "agent", version: "1" });
    await client.connect(new StreamableHTTPClientTransport(new URL(launched.mcp.url), { requestInit: { headers: { Authorization: `Bearer ${launched.mcp.token}` } } }));
    expect((await client.listTools()).tools.map((tool) => tool.name).sort()).toEqual(AGENT_TOOLS);

    const permission = client.callTool({ name: "permission", arguments: { tool_name: "Bash", input: { command: "ls" } } });
    const requestId = await stream.waitFor((event) =>
      event.type === "chat" && event.event.kind === "permission-request" ? event.event.requestId : undefined,
    );
    expect((await call(CHAT_PATHS.answers(session.id), { requestId, decision: "deny", message: "not now" })).status).toBe(204);
    expect(((await permission).content as { text: string }[])[0]?.text).toBe(JSON.stringify({ behavior: "deny", message: "not now" }));

    const moved = client.callTool({ name: "execute", arguments: { key: "dock.move", args: { side: "left" }, idempotencyKey: "move-1" } });
    const forwarded = await stream.waitFor((event) => (event.type === "catalog-call" ? event : undefined));
    expect(forwarded).toMatchObject({ screenId: "screen-1", call: { key: "dock.move", args: { side: "left" } }, by: { sessionId: session.id, title: "hello" } });
    expect(forwarded.call.idempotencyKey).toBe(`${session.id}:move-1`);
    const receipt: Receipt = {
      key: "dock.move",
      idempotencyKey: forwarded.call.idempotencyKey,
      status: "executed",
      state: { revision: 3, path: "/", theme: "light", language: null, dock: { side: "left", visibility: "shown" } },
    };
    expect((await call(CHAT_PATHS.catalogReceipts, { callId: forwarded.callId, receipt })).status).toBe(204);
    expect(JSON.parse(((await moved).content as { text: string }[])[0]?.text ?? "{}")).toMatchObject({ status: "executed", state: { revision: 3 } });

    await client.close();
    stream.close();
  });

  it("renames a conversation, deletes the app's copy of it, and refuses one still answering", async () => {
    const on = (id: string, method: string, body?: unknown) =>
      fetch(`${app.url}${CHAT_PATHS.session(id)}`, { method, headers: { [AUTH.headerName]: app.key, "content-type": "application/json" }, ...(body === undefined ? {} : { body: JSON.stringify(body) }) });
    const start = async () => (await (await call(CHAT_PATHS.sessions, { host: "claude", purpose: "assistant" })).json()) as ChatSessionSummary;
    const quiet = await start();
    expect(await (await on(quiet.id, "PATCH", { title: "  The harbor   plan " })).json()).toMatchObject({ id: quiet.id, title: "The harbor plan" });
    expect((await on(quiet.id, "PATCH", { title: " " })).status).toBe(400);
    const busy = await start();
    expect((await call(CHAT_PATHS.messages(busy.id), { text: "hello" })).status).toBe(202);
    const refused = await on(busy.id, "DELETE");
    expect([refused.status, ((await refused.json()) as { error: string }).error]).toEqual([409, ERROR_CODES.conversationAnswering]);
    expect((await on(quiet.id, "DELETE")).status).toBe(204);
    expect((await on(quiet.id, "GET")).status).toBe(404);
    expect((await on(busy.id, "GET")).status).toBe(200);
  });

  it("hands a table action's nested arguments to the screen as they were sent", async () => {
    const stream = await openStream(app);
    const descriptor = {
      key: "table.runs.view.set",
      kind: "navigate",
      description: "Set the runs table's view.",
      arguments: { type: "object", properties: {}, required: [], additionalProperties: false },
      jsonSchema: { type: "object", properties: { filters: { type: "array" } } },
    };
    expect((await call(CHAT_PATHS.catalogEntries, { screenId: "screen-1", descriptors: [descriptor] })).status).toBe(204);
    const session = (await (await call(CHAT_PATHS.sessions, { host: "claude", purpose: "assistant" })).json()) as ChatSessionSummary;
    await call(CHAT_PATHS.messages(session.id), { text: "hello" });
    const launched = { mcp: await claudeMcpOf(argsFile) };
    const client = new Client({ name: "agent", version: "1" });
    await client.connect(new StreamableHTTPClientTransport(new URL(launched.mcp.url), { requestInit: { headers: { Authorization: `Bearer ${launched.mcp.token}` } } }));
    const described: unknown = JSON.parse(((await client.callTool({ name: "describe", arguments: { key: "table.runs.view.set" } })).content as { text: string }[])[0]?.text ?? "{}");
    expect(described).toMatchObject({ key: "table.runs.view.set", jsonSchema: { type: "object" } });

    const filters = [{ column: "state", value: "armed" }];
    const set = client.callTool({ name: "execute", arguments: { key: "table.runs.view.set", args: { filters }, idempotencyKey: "view-1" } });
    const forwarded = await stream.waitFor((event) => (event.type === "catalog-call" ? event : undefined));
    expect(forwarded.call).toMatchObject({ key: "table.runs.view.set", args: { filters } });
    const receipt: Receipt = {
      key: "table.runs.view.set",
      idempotencyKey: forwarded.call.idempotencyKey,
      status: "executed",
      state: { revision: 1, path: "/", theme: "light", language: null, dock: { side: "bottom", visibility: "shown" } },
    };
    await call(CHAT_PATHS.catalogReceipts, { callId: forwarded.callId, receipt });
    expect(JSON.parse(((await set).content as { text: string }[])[0]?.text ?? "{}")).toMatchObject({ status: "executed" });

    await client.close();
    stream.close();
  });

  it("keeps the same tools while the screen changes, and lists what the screen offers now", async () => {
    const stream = await openStream(app);
    const action = (key: string) => ({ key, kind: "navigate", description: `${key}.`, arguments: { type: "object", properties: {}, required: [], additionalProperties: false } });
    await call(CHAT_PATHS.catalogEntries, { screenId: "screen-1", descriptors: [action("project.open")] });
    const session = (await (await call(CHAT_PATHS.sessions, { host: "claude", purpose: "assistant" })).json()) as ChatSessionSummary;
    await call(CHAT_PATHS.messages(session.id), { text: "hello" });
    const launched = { mcp: await claudeMcpOf(argsFile) };
    const client = new Client({ name: "agent", version: "1" });
    await client.connect(new StreamableHTTPClientTransport(new URL(launched.mcp.url), { requestInit: { headers: { Authorization: `Bearer ${launched.mcp.token}` } } }));
    const keys = async () =>
      (JSON.parse(((await client.callTool({ name: "catalog", arguments: {} })).content as { text: string }[])[0]?.text ?? "{}") as { actions: { key: string }[] }).actions.map(
        (entry) => entry.key,
      );
    expect(await keys()).toEqual(["project.open"]);
    await call(CHAT_PATHS.catalogEntries, { screenId: "screen-1", descriptors: [action("decision.open")] });
    expect(await keys()).toEqual(["decision.open"]);
    expect((await client.listTools()).tools.map((tool) => tool.name).sort()).toEqual(AGENT_TOOLS);
    const stale = client.callTool({ name: "execute", arguments: { key: "project.open", idempotencyKey: "stale-1" } });
    const forwarded = await stream.waitFor((event) => (event.type === "catalog-call" ? event : undefined));
    expect(forwarded.call.key).toBe("project.open");
    const receipt: Receipt = { key: "project.open", idempotencyKey: forwarded.call.idempotencyKey, status: "rejected", reason: "unknown-action", state: { revision: 2, path: "/decisions", theme: "light", language: null, dock: { side: "bottom", visibility: "shown" } } };
    await call(CHAT_PATHS.catalogReceipts, { callId: forwarded.callId, receipt });
    expect(JSON.parse(((await stale).content as { text: string }[])[0]?.text ?? "{}")).toMatchObject({ status: "rejected", reason: "unknown-action" });
    await client.close();
    stream.close();
  });
});
