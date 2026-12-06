import { McpServer } from "@modelcontextprotocol/sdk/server/mcp.js";
import { StreamableHTTPServerTransport } from "@modelcontextprotocol/sdk/server/streamableHttp.js";
import type { FastifyInstance, FastifyReply, FastifyRequest } from "fastify";
import { z } from "zod";
import type { ArgumentField, ArgumentSchema, Receipt } from "../../../../contracts/catalog.js";
import { toolNameOf } from "../../../../contracts/catalog.js";
import { CHAT_PATHS, MCP_SERVER_NAME, PERMISSION_TOOL } from "../../../../contracts/chat.js";
import { ERROR_CODES, HTTP_STATUS } from "../../../../contracts/api.js";
import type { CatalogBridge } from "../../../application/chat/catalog-bridge.js";
import type { ChatService } from "../../../application/chat/chat-service.js";
import { sessionTools } from "../../../domain/chat/session-tools.js";

const BEARER = /^Bearer\s+(.+)$/;

/** A catalog argument as the zod shape the MCP SDK turns into the tool's JSON schema. */
const zodField = (field: ArgumentField): z.ZodType => {
  if (field.type === "string") {
    const [first, ...rest] = field.enum ?? [];
    return (first === undefined ? z.string() : z.enum([first, ...rest])).describe(field.description);
  }
  if (field.type === "number") {
    let number = z.number();
    if (field.minimum !== undefined) number = number.min(field.minimum);
    if (field.maximum !== undefined) number = number.max(field.maximum);
    return number.describe(field.description);
  }
  return z.boolean().describe(field.description);
};

export const zodShape = (schema: ArgumentSchema): Record<string, z.ZodType> =>
  Object.fromEntries(
    Object.entries(schema.properties).map(([name, field]) => [name, schema.required.includes(name) ? zodField(field) : zodField(field).optional()]),
  );

const text = (value: unknown) => ({ content: [{ type: "text" as const, text: typeof value === "string" ? value : JSON.stringify(value) }] });

let callCounter = 0;

/**
 * Each chat session's own MCP server, reachable only with that session's token: the permission tool
 * its agent asks through, and the catalog's actions it may call, scoped to the session's project.
 */
export const registerSessionMcp = (app: FastifyInstance, chat: ChatService, bridge: CatalogBridge): void => {
  const handle = async (request: FastifyRequest<{ Params: { id: string } }>, reply: FastifyReply) => {
    const sessionId = request.params.id;
    const token = BEARER.exec(request.headers.authorization ?? "")?.[1] ?? "";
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
      async ({ tool_name, input }) => text(await chat.requestPermission(sessionId, token, tool_name, input)),
    );

    for (const tool of sessionTools(bridge.descriptors(), session.projectId)) {
      server.registerTool(
        toolNameOf(tool.descriptor.key),
        {
          description: `${tool.descriptor.description} Returns a receipt; pass its state.revision as expectedRevision on your next call.`,
          inputSchema:
            tool.descriptor.jsonSchema === undefined
              ? { ...zodShape(tool.schema), expectedRevision: z.number().int().optional() }
              : {
                  args: z.record(z.string(), z.unknown()).describe(`The action's arguments, as this JSON schema says: ${JSON.stringify(tool.descriptor.jsonSchema)}`),
                  expectedRevision: z.number().int().optional(),
                },
        },
        async (input: Record<string, unknown>) => {
          const { expectedRevision, ...fields } = input;
          // A nested action's arguments arrive under `args`; flat ones arrive as the input itself.
          const rest = tool.descriptor.jsonSchema === undefined ? fields : ((fields["args"] as Record<string, unknown> | undefined) ?? {});
          callCounter += 1;
          const receipt: Receipt = await bridge.call({
            key: tool.descriptor.key,
            args: { ...rest, ...tool.bound },
            ...(typeof expectedRevision === "number" ? { expectedRevision } : {}),
            idempotencyKey: `${sessionId}-${Date.now()}-${callCounter}`,
          }, { sessionId, title: session.title });
          return text(receipt);
        },
      );
    }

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
