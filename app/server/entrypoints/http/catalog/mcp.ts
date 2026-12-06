import { McpServer } from "@modelcontextprotocol/sdk/server/mcp.js";
import { StreamableHTTPServerTransport } from "@modelcontextprotocol/sdk/server/streamableHttp.js";
import type { FastifyInstance, FastifyReply, FastifyRequest } from "fastify";
import { z } from "zod";
import type { ActionDescriptor, CatalogEntry } from "../../../../contracts/catalog.js";
import { CATALOG_MCP_PATH } from "../../../../contracts/catalog.js";
import { MCP_SERVER_NAME } from "../../../../contracts/chat.js";
import { NoScreenError, type CatalogBridge } from "../../../application/chat/catalog-bridge.js";
import { HTTP_STATUS } from "../../../../contracts/api.js";

const text = (value: unknown, isError = false) => ({
  content: [{ type: "text" as const, text: typeof value === "string" ? value : JSON.stringify(value) }],
  ...(isError ? { isError: true } : {}),
});

const entriesOf = (descriptors: readonly ActionDescriptor[]): CatalogEntry[] =>
  descriptors
    .map(({ key, kind, description }) => ({ key, kind, description }))
    .sort((a, b) => a.key.localeCompare(b.key));

/**
 * The catalog for an agent on this computer, outside the browser. It lists the actions the open
 * screen offers, describes one and runs one. The screen checks the call, holds a write until the
 * person approves it and returns the receipt. The app's key guards this path. A chat session's
 * endpoint is a different path and checks that session's token instead.
 */
export const registerCatalogMcp = (app: FastifyInstance, bridge: CatalogBridge): void => {
  const handle = async (request: FastifyRequest, reply: FastifyReply) => {
    const server = new McpServer({ name: MCP_SERVER_NAME, version: "1" });

    server.registerTool(
      "catalog",
      {
        description: "Lists the actions the open screen offers right now, each with its key, kind and one sentence. Describe one, then execute it.",
        inputSchema: {},
      },
      async () => {
        if (!bridge.hasScreen()) return text({ screenOpen: false, actions: [], detail: new NoScreenError().message });
        return text({ screenOpen: true, actions: entriesOf(bridge.descriptors()) });
      },
    );

    server.registerTool(
      "describe",
      {
        description: "Returns one action's kind and arguments. key is an action key from catalog.",
        inputSchema: { key: z.string().describe("The action key from catalog, such as dock.move.") },
      },
      async ({ key }) => {
        if (!bridge.hasScreen()) return text(new NoScreenError().message, true);
        const descriptor = bridge.descriptors().find((candidate) => candidate.key === key);
        return descriptor === undefined ? text(`no action ${key} is on the open screen`, true) : text(descriptor);
      },
    );

    server.registerTool(
      "execute",
      {
        description:
          "Runs one action on the open screen and returns its receipt. Pass expectedRevision from the last receipt so a stale call is refused, and your own idempotencyKey so the same key runs once. A write waits for approval in the app, and the receipt then says awaiting-approval.",
        inputSchema: {
          key: z.string().describe("The action key from catalog."),
          args: z.record(z.string(), z.unknown()).optional().describe("The action's arguments. Omit them when it takes none."),
          expectedRevision: z.number().int().optional().describe("The revision from the last receipt. An older one is refused."),
          idempotencyKey: z.string().describe("Your replay id. The same key runs once."),
        },
      },
      async ({ key, args, expectedRevision, idempotencyKey }) => {
        try {
          const receipt = await bridge.call({
            key,
            args: args ?? {},
            ...(expectedRevision === undefined ? {} : { expectedRevision }),
            idempotencyKey,
          });
          return text(receipt);
        } catch (error) {
          return text(error instanceof Error ? error.message : String(error), true);
        }
      },
    );

    // No session: each request stands alone, which is all a local agent needs.
    const transport = new StreamableHTTPServerTransport({ enableJsonResponse: true });
    reply.hijack();
    reply.raw.on("close", () => {
      void transport.close();
      void server.close();
    });
    await server.connect(transport);
    await transport.handleRequest(request.raw, reply.raw, request.body);
  };

  app.post(CATALOG_MCP_PATH, handle);
  app.get(CATALOG_MCP_PATH, async (_request, reply) => reply.code(HTTP_STATUS.methodNotAllowed).send());
  app.delete(CATALOG_MCP_PATH, async (_request, reply) => reply.code(HTTP_STATUS.methodNotAllowed).send());
};
