import { mkdtemp, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { Client } from "@modelcontextprotocol/sdk/client/index.js";
import { StreamableHTTPClientTransport } from "@modelcontextprotocol/sdk/client/streamableHttp.js";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { API_PATHS, AUTH, ERROR_CODES } from "../contracts/api.js";
import type { ActionCall, ActionDescriptor, AppState, Receipt } from "../contracts/catalog.js";
import {
  ACTION_KINDS,
  APPROVAL_POLICIES,
  CATALOG_MCP_PATH,
  RECEIPT_REASONS,
  RECEIPT_STATUSES,
  checkArguments,
  needsApproval,
} from "../contracts/catalog.js";
import { CHAT_PATHS } from "../contracts/chat.js";
import type { AppEvent } from "../contracts/events.js";
import { EVENT_TYPES } from "../contracts/events.js";
import { type RunningServer, startServer } from "./support/server.js";

const revision = 4;
const state: AppState = {
  revision,
  path: "/",
  theme: "light",
  language: null,
  dock: { side: "bottom", visibility: "shown" },
};

const descriptors: readonly ActionDescriptor[] = [
  {
    key: "dock.move",
    kind: ACTION_KINDS.preference,
    description: "Move the dock.",
    arguments: {
      type: "object",
      properties: { side: { type: "string", enum: ["left", "right", "top", "bottom"], description: "which edge" } },
      required: ["side"],
      additionalProperties: false,
    },
  },
  {
    key: "decision.answer",
    kind: ACTION_KINDS.write,
    description: "Answer a parked decision.",
    arguments: {
      type: "object",
      properties: { choice: { type: "string", description: "the answer" } },
      required: ["choice"],
      additionalProperties: false,
    },
  },
];

/** What the open screen answers, using the same checks and approval rule as the catalog. */
const receiptFor = (call: ActionCall, ran: string[]): Receipt => {
  const base = { key: call.key, idempotencyKey: call.idempotencyKey, state };
  const descriptor = descriptors.find((candidate) => candidate.key === call.key);
  if (descriptor === undefined) return { ...base, status: RECEIPT_STATUSES.rejected, reason: RECEIPT_REASONS.unknownAction };
  const detail = checkArguments(descriptor.arguments, call.args);
  if (detail !== undefined) return { ...base, status: RECEIPT_STATUSES.rejected, reason: RECEIPT_REASONS.invalidArguments, detail };
  if (call.expectedRevision !== undefined && call.expectedRevision !== revision) {
    return { ...base, status: RECEIPT_STATUSES.stale, reason: RECEIPT_REASONS.staleRevision };
  }
  if (needsApproval(descriptor, APPROVAL_POLICIES.writes)) return { ...base, status: RECEIPT_STATUSES.awaitingApproval };
  ran.push(call.key);
  return { ...base, status: RECEIPT_STATUSES.executed, result: { applied: true } };
};

const isTextBlock = (entry: unknown): entry is { readonly type: "text"; readonly text: string } =>
  typeof entry === "object" && entry !== null && "type" in entry && entry.type === "text" && "text" in entry && typeof entry.text === "string";

const toolValue = (result: unknown): unknown => {
  if (typeof result !== "object" || result === null || !("content" in result) || !Array.isArray(result.content)) {
    throw new Error("the tool returned no content");
  }
  const text = result.content.find(isTextBlock)?.text ?? "";
  try {
    return JSON.parse(text) as unknown;
  } catch {
    return text;
  }
};

describe("the catalog over MCP", () => {
  let root: string;
  let app: RunningServer;

  beforeEach(async () => {
    root = await mkdtemp(join(tmpdir(), "nightshift-mcp-"));
    const env = { HOME: root, XDG_CONFIG_HOME: join(root, "config") };
    app = await startServer(env);
  });

  afterEach(async () => {
    await app.close();
    await rm(root, { recursive: true, force: true });
  });

  const endpoint = () => `${app.url}${CATALOG_MCP_PATH}`;

  const connect = (key?: string) => {
    const client = new Client({ name: "outside-agent", version: "1" });
    const headers = key === undefined ? {} : { [AUTH.headerName]: key };
    return client.connect(new StreamableHTTPClientTransport(new URL(endpoint()), { requestInit: { headers } })).then(() => client);
  };

  it("refuses a client that does not have the key", async () => {
    const missing = await fetch(endpoint(), { method: "POST", headers: { "content-type": "application/json" }, body: "{}" });
    expect(missing.status).toBe(401);
    expect(await missing.json()).toEqual({ error: ERROR_CODES.unauthorized });
    const wrong = await fetch(endpoint(), {
      method: "POST",
      headers: { "content-type": "application/json", [AUTH.headerName]: "not-the-key" },
      body: "{}",
    });
    expect(wrong.status).toBe(401);
    await expect(connect()).rejects.toThrow();
  });

  it("lists the actions, describes one, and returns the screen's receipt", async () => {
    const ran: string[] = [];
    const forwarded: ActionCall[] = [];
    const client = await connect(app.key);
    expect((await client.listTools()).tools.map((tool) => tool.name).sort()).toEqual(["catalog", "describe", "execute"]);

    const closed = toolValue(await client.callTool({ name: "catalog", arguments: {} }));
    expect(closed).toMatchObject({ screenOpen: false, actions: [] });
    const refused = await client.callTool({ name: "execute", arguments: { key: "dock.move", args: { side: "left" }, idempotencyKey: "early" } });
    expect(refused.isError).toBe(true);
    expect(toolValue(refused)).toContain("open the app");

    const response = await fetch(`${app.url}${API_PATHS.events}`, { headers: { [AUTH.headerName]: app.key } });
    const reader: ReadableStreamDefaultReader<Uint8Array> | undefined = response.body?.getReader();
    if (reader === undefined) throw new Error("the live stream has no body");
    const decoder = new TextDecoder();
    let buffer = "";
    const answered = new Set<string>();
    const reading = (async () => {
      for (;;) {
        const { value, done } = await reader.read();
        if (done) return;
        buffer += decoder.decode(value, { stream: true });
        const blocks = buffer.split("\n\n");
        buffer = blocks.pop() ?? "";
        for (const block of blocks) {
          const data = block.split("\n").find((line) => line.startsWith("data: "));
          if (data === undefined) continue;
          const event = JSON.parse(data.slice(6)) as AppEvent;
          if (event.type !== EVENT_TYPES.catalogCall || answered.has(event.callId)) continue;
          answered.add(event.callId);
          forwarded.push(event.call);
          const post = (receipt: Receipt) => fetch(`${app.url}${CHAT_PATHS.catalogReceipts}`, {
            method: "POST",
            headers: { [AUTH.headerName]: app.key, "content-type": "application/json" },
            body: JSON.stringify({ callId: event.callId, receipt }),
          });
          const receipt = receiptFor(event.call, ran);
          await post(receipt);
          // The person is asked, and declines: the agent hears that, not that they are being asked.
          if (receipt.status === RECEIPT_STATUSES.awaitingApproval) await post({ ...receipt, status: RECEIPT_STATUSES.rejected, reason: RECEIPT_REASONS.declinedByPerson });
        }
      }
    })();

    expect((await fetch(`${app.url}${CHAT_PATHS.catalogEntries}`, {
      method: "PUT",
      headers: { [AUTH.headerName]: app.key, "content-type": "application/json" },
      body: JSON.stringify({ screenId: "screen-1", descriptors }),
    })).status).toBe(204);

    const listed = toolValue(await client.callTool({ name: "catalog", arguments: {} }));
    expect(listed).toEqual({
      screenOpen: true,
      actions: [
        { key: "decision.answer", kind: "write", description: "Answer a parked decision." },
        { key: "dock.move", kind: "preference", description: "Move the dock." },
      ],
    });

    const described = toolValue(await client.callTool({ name: "describe", arguments: { key: "dock.move" } }));
    expect(described).toMatchObject({ key: "dock.move", arguments: { required: ["side"] } });
    const missing = await client.callTool({ name: "describe", arguments: { key: "no.such" } });
    expect(missing.isError).toBe(true);
    expect(toolValue(missing)).toContain("no.such");

    const unknown = toolValue(await client.callTool({ name: "execute", arguments: { key: "no.such", idempotencyKey: "unknown-1" } }));
    expect(unknown).toMatchObject({ status: "rejected", reason: "unknown-action" });

    const invalid = toolValue(
      await client.callTool({ name: "execute", arguments: { key: "dock.move", args: { side: "middle" }, idempotencyKey: "bad-1" } }),
    );
    expect(invalid).toMatchObject({ status: "rejected", reason: "invalid-arguments", detail: expect.stringContaining("side") as string });

    const stale = toolValue(
      await client.callTool({
        name: "execute",
        arguments: { key: "dock.move", args: { side: "left" }, expectedRevision: revision - 1, idempotencyKey: "stale-1" },
      }),
    );
    expect(stale).toMatchObject({ status: "stale", reason: "stale-revision", state: { revision } });

    const moved = toolValue(
      await client.callTool({
        name: "execute",
        arguments: { key: "dock.move", args: { side: "left" }, expectedRevision: revision, idempotencyKey: "move-1" },
      }),
    );
    expect(moved).toMatchObject({ status: "executed", idempotencyKey: "move-1", state: { revision }, result: { applied: true } });
    expect(forwarded.find((call) => call.idempotencyKey === "move-1")).toMatchObject({
      key: "dock.move",
      args: { side: "left" },
      expectedRevision: revision,
    });

    const write = toolValue(
      await client.callTool({
        name: "execute",
        arguments: { key: "decision.answer", args: { choice: "yes" }, idempotencyKey: "write-1" },
      }),
    );
    expect(write).toMatchObject({ status: "rejected", reason: "declined-by-person", key: "decision.answer", idempotencyKey: "write-1" });
    expect(ran).toEqual(["dock.move"]);

    await client.close();
    await reader.cancel();
    await reading;
  });
});
