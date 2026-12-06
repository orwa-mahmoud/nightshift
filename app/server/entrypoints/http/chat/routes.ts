import type { FastifyInstance } from "fastify";
import type { ActionDescriptor, Receipt } from "../../../../contracts/catalog.js";
import type { AnswerRequest, ChangeSessionRequest, StartSessionRequest } from "../../../../contracts/chat.js";
import { CHAT_HOSTS, CHAT_PATHS, PERMISSION_DECISIONS, SESSION_PURPOSES } from "../../../../contracts/chat.js";
import { ChatRequestError } from "../../../application/chat/chat-service.js";
import type { HttpArea } from "../area.js";
import { registerSessionMcp } from "./mcp.js";
import { HTTP_STATUS } from "../../../../contracts/api.js";

const oneOf = <T extends string>(values: Readonly<Record<string, T>>, value: unknown): value is T =>
  typeof value === "string" && (Object.values(values) as string[]).includes(value);

const parseStart = (body: unknown): StartSessionRequest => {
  const input = (body ?? {}) as Record<string, unknown>;
  if (!oneOf(CHAT_HOSTS, input["host"])) throw new ChatRequestError("host must be one of the chat agents");
  if (!oneOf(SESSION_PURPOSES, input["purpose"])) throw new ChatRequestError(`purpose must be one of ${Object.values(SESSION_PURPOSES).join(", ")}`);
  if (input["model"] !== undefined && typeof input["model"] !== "string") throw new ChatRequestError("model must be text");
  if (input["projectId"] !== undefined && typeof input["projectId"] !== "string") throw new ChatRequestError("projectId must be text");
  return {
    host: input["host"],
    purpose: input["purpose"],
    ...(typeof input["model"] === "string" ? { model: input["model"] } : {}),
    ...(typeof input["projectId"] === "string" ? { projectId: input["projectId"] } : {}),
  };
};

const parseAnswer = (body: unknown): AnswerRequest => {
  const input = (body ?? {}) as Record<string, unknown>;
  if (typeof input["requestId"] !== "string") throw new ChatRequestError("requestId is required");
  if (!oneOf(PERMISSION_DECISIONS, input["decision"])) throw new ChatRequestError("decision must be allow or deny");
  const answers = input["answers"];
  if (answers !== undefined && (typeof answers !== "object" || answers === null || Object.values(answers).some((value) => typeof value !== "string"))) {
    throw new ChatRequestError("answers must map each question to the chosen answer");
  }
  return {
    requestId: input["requestId"],
    decision: input["decision"],
    ...(answers === undefined ? {} : { answers: answers as Record<string, string> }),
    ...(typeof input["message"] === "string" ? { message: input["message"] } : {}),
  };
};

const parseChange = (body: unknown): ChangeSessionRequest => {
  const input = (body ?? {}) as Record<string, unknown>;
  if (input["host"] !== undefined && !oneOf(CHAT_HOSTS, input["host"])) throw new ChatRequestError("host must be one of the chat agents");
  const model = input["model"];
  if (model !== undefined && model !== null && typeof model !== "string") throw new ChatRequestError("model must be text, or null for the host's default");
  if (input["host"] === undefined && model === undefined) throw new ChatRequestError("name a host, a model or both");
  return {
    ...(oneOf(CHAT_HOSTS, input["host"]) ? { host: input["host"] } : {}),
    ...(model === undefined ? {} : { model: model === "" ? null : (model as string | null) }),
  };
};

export const chatArea: HttpArea = {
  id: "chat",
  register(app: FastifyInstance, services) {
    app.get(CHAT_PATHS.sessions, async () => ({ hosts: services.chat.hosts(), sessions: services.chat.list() }));
    app.post(CHAT_PATHS.sessions, async (request) => services.chat.start(parseStart(request.body)));
    app.get<{ Params: { id: string } }>("/api/chat/sessions/:id", async (request) => services.chat.detail(request.params.id));
    app.patch<{ Params: { id: string } }>("/api/chat/sessions/:id", async (request) => services.chat.change(request.params.id, parseChange(request.body)));
    app.post<{ Params: { id: string } }>("/api/chat/sessions/:id/stop", async (request, reply) => {
      await services.chat.stopSession(request.params.id);
      return reply.code(HTTP_STATUS.noContent).send();
    });
    app.post<{ Params: { id: string } }>("/api/chat/sessions/:id/messages", async (request, reply) => {
      const text = (request.body as { text?: unknown } | undefined)?.text;
      if (typeof text !== "string") throw new ChatRequestError("text is required");
      await services.chat.send(request.params.id, text);
      return reply.code(HTTP_STATUS.accepted).send({ accepted: true });
    });
    app.post<{ Params: { id: string } }>("/api/chat/sessions/:id/answers", async (request, reply) => {
      await services.chat.answer(request.params.id, parseAnswer(request.body));
      return reply.code(HTTP_STATUS.noContent).send();
    });
    app.get<{ Params: { id: string } }>("/api/chat/sessions/:id/transcript", async (request, reply) =>
      reply.type("text/markdown; charset=utf-8").send(await services.chat.transcript(request.params.id)),
    );

    app.put(CHAT_PATHS.catalogEntries, async (request, reply) => {
      const body = (request.body ?? {}) as { screenId?: unknown; descriptors?: unknown };
      if (typeof body.screenId !== "string" || !Array.isArray(body.descriptors)) throw new ChatRequestError("screenId and a list of descriptors are required");
      services.bridge.report(body.screenId, body.descriptors as ActionDescriptor[]);
      return reply.code(HTTP_STATUS.noContent).send();
    });
    app.post(CHAT_PATHS.catalogReceipts, async (request, reply) => {
      const body = (request.body ?? {}) as { callId?: unknown; receipt?: unknown };
      if (typeof body.callId !== "string" || typeof body.receipt !== "object" || body.receipt === null) {
        throw new ChatRequestError("callId and receipt are required");
      }
      services.bridge.resolve(body.callId, body.receipt as Receipt);
      return reply.code(HTTP_STATUS.noContent).send();
    });

    registerSessionMcp(app, services.chat, services.bridge);
  },
};
