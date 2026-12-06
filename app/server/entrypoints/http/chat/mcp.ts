import { McpServer } from "@modelcontextprotocol/sdk/server/mcp.js";
import { StreamableHTTPServerTransport } from "@modelcontextprotocol/sdk/server/streamableHttp.js";
import type { FastifyInstance, FastifyReply, FastifyRequest } from "fastify";
import { z } from "zod";
import { CHAT_PATHS, MCP_SERVER_NAME, PERMISSION_TOOL } from "../../../../contracts/chat.js";
import { ERROR_CODES, HTTP_STATUS } from "../../../../contracts/api.js";
import type { CatalogBridge } from "../../../application/chat/catalog-bridge.js";
import type { ChatService } from "../../../application/chat/chat-service.js";
import { sessionTools } from "../../../domain/chat/session-tools.js";
import { registerCatalogTools, toolText } from "../catalog-tools.js";

const BEARER = "Bearer ";

/**
 * Each chat session's own MCP server, reachable only with that session's token: the permission tool
 * its agent asks through, and the catalog's three tools, scoped to the session's project.
 */
export const registerSessionMcp = (app: FastifyInstance, chat: ChatService, bridge: CatalogBridge): void => {
  const handle = async (request: FastifyRequest<{ Params: { id: string } }>, reply: FastifyReply) => {
    const sessionId = request.params.id;
    const authorization = request.headers.authorization ?? "";
    const token = authorization.startsWith(BEARER) ? authorization.slice(BEARER.length).trim() : "";
    if (!chat.tokenMatches(sessionId, token)) {
      await reply.code(HTTP_STATUS.unauthorized).send({ error: ERROR_CODES.unauthorized });
      return;
    }
    const session = chat.session(sessionId);
    const server = new McpServer({ name: MCP_SERVER_NAME, version: "1" });

    server.registerTool(
      PERMISSION_TOOL,
      {
        description: "Asks the person whether a tool call may run, or puts a question to them.",
        inputSchema: { tool_name: z.string(), input: z.unknown(), tool_use_id: z.string().optional() },
      },
      async ({ tool_name, input }, extra) => toolText(await chat.requestPermission(sessionId, token, tool_name, input, extra.signal)),
    );

    registerCatalogTools(server, {
      hasScreen: () => bridge.hasScreen(),
      tools: () => sessionTools(bridge.descriptors(), session.projectId),
      // The session's id keeps its replay keys apart from every other agent's.
      call: (call) => bridge.call({ ...call, idempotencyKey: `${sessionId}:${call.idempotencyKey}` }, { sessionId, title: session.title }),
    });

    // No session id: each request is complete on its own, which is all a local agent needs.
    const transport = new StreamableHTTPServerTransport({ enableJsonResponse: true });
    reply.hijack();
    reply.raw.on("close", () => {
      void transport.close();
      void server.close();
    });
    await server.connect(transport);
    await transport.handleRequest(request.raw, reply.raw, request.body);
  };

  app.post<{ Params: { id: string } }>(`${CHAT_PATHS.mcpPrefix}sessions/:id`, handle);
  app.get<{ Params: { id: string } }>(`${CHAT_PATHS.mcpPrefix}sessions/:id`, async (_request, reply) => reply.code(HTTP_STATUS.methodNotAllowed).send());
  app.delete<{ Params: { id: string } }>(`${CHAT_PATHS.mcpPrefix}sessions/:id`, async (_request, reply) => reply.code(HTTP_STATUS.methodNotAllowed).send());
};
