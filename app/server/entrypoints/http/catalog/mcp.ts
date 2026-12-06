import { McpServer } from "@modelcontextprotocol/sdk/server/mcp.js";
import { StreamableHTTPServerTransport } from "@modelcontextprotocol/sdk/server/streamableHttp.js";
import type { FastifyInstance, FastifyReply, FastifyRequest } from "fastify";
import { CATALOG_MCP_PATH } from "../../../../contracts/catalog.js";
import { MCP_SERVER_NAME } from "../../../../contracts/chat.js";
import type { CatalogBridge } from "../../../application/chat/catalog-bridge.js";
import { sessionTools } from "../../../domain/chat/session-tools.js";
import { registerCatalogTools } from "../catalog-tools.js";
import { HTTP_STATUS } from "../../../../contracts/api.js";

/**
 * The catalog for an agent on this computer, outside the browser. It lists the actions the open
 * screen offers, describes one and runs one. The screen checks the call, holds a write until the
 * person approves it and returns the receipt. The app's key guards this path. A chat session's
 * endpoint is a different path and checks that session's token instead.
 */
export const registerCatalogMcp = (app: FastifyInstance, bridge: CatalogBridge): void => {
  const handle = async (request: FastifyRequest, reply: FastifyReply) => {
    const server = new McpServer({ name: MCP_SERVER_NAME, version: "1" });

    registerCatalogTools(server, {
      hasScreen: () => bridge.hasScreen(),
      tools: () => sessionTools(bridge.descriptors(), null),
      call: (call) => bridge.call(call),
    });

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
