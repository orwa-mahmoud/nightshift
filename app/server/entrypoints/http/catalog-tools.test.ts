import { Client } from "@modelcontextprotocol/sdk/client/index.js";
import { InMemoryTransport } from "@modelcontextprotocol/sdk/inMemory.js";
import { McpServer } from "@modelcontextprotocol/sdk/server/mcp.js";
import { describe, expect, it } from "vitest";
import type { ActionCall, ActionDescriptor, Receipt } from "../../../contracts/catalog.js";
import { sessionTools } from "../../domain/chat/session-tools.js";
import { registerCatalogTools } from "./catalog-tools.js";

const OPEN_PLAN: ActionDescriptor = {
  key: "plan.open",
  kind: "navigate",
  description: "Open a plan.",
  projectArgument: "projectId",
  arguments: {
    type: "object",
    properties: { projectId: { type: "string", description: "The project." }, planKey: { type: "string", description: "The plan." } },
    required: ["projectId", "planKey"],
    additionalProperties: false,
  },
};

const connect = async (projectId: string | null, calls: ActionCall[]) => {
  const server = new McpServer({ name: "nightshift", version: "1" });
  registerCatalogTools(server, {
    hasScreen: () => true,
    tools: () => sessionTools([OPEN_PLAN], projectId),
    call: (call): Promise<Receipt> => {
      calls.push(call);
      return Promise.resolve({ key: call.key, idempotencyKey: call.idempotencyKey, status: "executed", state: { revision: 1, path: "/", focusMode: false, theme: null, language: null, dock: null } });
    },
  });
  const [clientSide, serverSide] = InMemoryTransport.createLinkedPair();
  await server.connect(serverSide);
  const client = new Client({ name: "agent", version: "1" });
  await client.connect(clientSide);
  return client;
};

const text = (result: unknown): string => ((result as { content: { text: string }[] }).content[0]?.text ?? "");

describe("the catalog's tools for a session", () => {
  it("keep a project session on its own project, whatever project the agent names", async () => {
    const calls: ActionCall[] = [];
    const client = await connect("harbor-id", calls);
    const described = JSON.parse(text(await client.callTool({ name: "describe", arguments: { key: "plan.open" } }))) as ActionDescriptor;
    expect(Object.keys(described.arguments.properties)).toEqual(["planKey"]);
    await client.callTool({ name: "execute", arguments: { key: "plan.open", args: { projectId: "keel-id", planKey: "p" }, idempotencyKey: "k" } });
    expect(calls[0]?.args).toEqual({ projectId: "harbor-id", planKey: "p" });
  });

  it("let the assistant name any project", async () => {
    const calls: ActionCall[] = [];
    const client = await connect(null, calls);
    await client.callTool({ name: "execute", arguments: { key: "plan.open", args: { projectId: "keel-id", planKey: "p" }, idempotencyKey: "k" } });
    expect(calls[0]?.args).toEqual({ projectId: "keel-id", planKey: "p" });
  });
});
