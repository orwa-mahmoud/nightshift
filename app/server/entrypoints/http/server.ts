import { existsSync } from "node:fs";
import { join } from "node:path";
import fastifyStatic from "@fastify/static";
import Fastify, { type FastifyInstance, type FastifyServerOptions } from "fastify";
import { AUTH, ERROR_CODES, HTTP_STATUS } from "../../../contracts/api.js";
import type { AreaServices } from "./area.js";
import { HTTP_AREAS } from "./areas.js";
import { registerEventStream } from "./events.js";
import { registerCatalogMcp } from "./catalog/mcp.js";
import { createGuard, keyCookie, keysMatch } from "./guard.js";
import { InvalidSettingsError } from "../../domain/settings.js";
import { ChatRequestError, UnknownSessionError } from "../../application/chat/chat-service.js";
import { NoScreenError } from "../../application/chat/catalog-bridge.js";
import { AgentRequestError } from "../../application/agents/agents-service.js";
import { FolderRequestError, PluginMissingError } from "../../application/projects/project-commands.js";
import { ScheduleRequestError } from "../../application/schedules/schedule-commands.js";
import { NsCommandError } from "../../application/ns-command-error.js";

const hasCode = (error: unknown, code: string): boolean =>
  typeof error === "object" && error !== null && "code" in error && error.code === code;

const INDEX_FILE = "index.html";

/** The bare server: its logger is what every other part logs through. */
export const createHttpApp = (logger: FastifyServerOptions["logger"]): FastifyInstance =>
  // Open screens hold a live stream; closing ends those connections instead of waiting on them forever.
  Fastify({ logger: logger ?? false, forceCloseConnections: true });

export interface HttpRoutesOptions {
  readonly key: string;
  readonly port: () => number;
  readonly uiRoot: string;
  readonly services: AreaServices;
}

export const configureHttpApp = async (app: FastifyInstance, options: HttpRoutesOptions): Promise<void> => {
  app.addHook("onRequest", createGuard(options.port, options.key));

  // The link the terminal prints carries the key once; it moves into a cookie and leaves the address bar.
  app.addHook("onRequest", async (request, reply) => {
    if (request.method !== "GET" || request.url.startsWith("/api/")) return;
    const url = new URL(request.url, "http://local");
    const given = url.searchParams.get(AUTH.queryParam);
    if (given === null) return;
    url.searchParams.delete(AUTH.queryParam);
    if (keysMatch(given, options.key)) reply.header("set-cookie", keyCookie(options.key));
    await reply.redirect(`${url.pathname}${url.search}`, 303);
  });

  app.setErrorHandler(async (error, request, reply) => {
    if (error instanceof InvalidSettingsError) {
      request.log.warn({ field: error.field, url: request.url }, "refused an invalid settings change");
      await reply.code(HTTP_STATUS.badRequest).send({ error: ERROR_CODES.invalidSettings });
      return;
    }
    if (error instanceof ChatRequestError) {
      await reply.code(HTTP_STATUS.badRequest).send({ error: ERROR_CODES.invalidRequest, detail: error.message });
      return;
    }
    if (error instanceof ScheduleRequestError) {
      await reply.code(HTTP_STATUS.badRequest).send({ error: ERROR_CODES.invalidRequest, detail: error.message });
      return;
    }
    if (error instanceof NsCommandError) {
      request.log.warn({ err: error, url: request.url }, "the plugin refused a request");
      await reply.code(HTTP_STATUS.badRequest).send({ error: ERROR_CODES.invalidRequest, detail: error.stderr.trim() || error.message });
      return;
    }
    if (error instanceof FolderRequestError) {
      await reply.code(HTTP_STATUS.badRequest).send({ error: ERROR_CODES.invalidRequest, detail: error.message });
      return;
    }
    if (error instanceof PluginMissingError) {
      await reply.code(HTTP_STATUS.conflict).send({ error: ERROR_CODES.pluginMissing });
      return;
    }
    if (error instanceof AgentRequestError) {
      await reply.code(HTTP_STATUS.badRequest).send({ error: ERROR_CODES.invalidRequest, detail: error.message });
      return;
    }
    if (error instanceof UnknownSessionError) {
      await reply.code(HTTP_STATUS.notFound).send({ error: ERROR_CODES.notFound });
      return;
    }
    if (error instanceof NoScreenError) {
      await reply.code(HTTP_STATUS.conflict).send({ error: ERROR_CODES.noScreen });
      return;
    }
    if (hasCode(error, "FST_ERR_CTP_BODY_TOO_LARGE")) {
      await reply.code(HTTP_STATUS.payloadTooLarge).send({ error: ERROR_CODES.imageTooLarge });
      return;
    }
    if (hasCode(error, "FST_ERR_CTP_INVALID_MEDIA_TYPE")) {
      await reply.code(HTTP_STATUS.unsupportedMediaType).send({ error: ERROR_CODES.unsupportedImage });
      return;
    }
    request.log.error({ err: error, method: request.method, url: request.url }, "request failed");
    await reply.code(HTTP_STATUS.internalError).send({ error: ERROR_CODES.internal });
  });

  for (const area of HTTP_AREAS) area.register(app, options.services);
  registerCatalogMcp(app, options.services.bridge);
  registerEventStream(app, options.services.events);

  const hasUi = existsSync(join(options.uiRoot, INDEX_FILE));
  if (hasUi) await app.register(fastifyStatic, { root: options.uiRoot, index: INDEX_FILE, wildcard: false });

  app.setNotFoundHandler(async (request, reply) => {
    if (request.url.startsWith("/api/") || request.method !== "GET" || !hasUi) {
      await reply.code(HTTP_STATUS.notFound).send({ error: ERROR_CODES.notFound });
      return;
    }
    // Every screen is one page; the router in the browser picks the view.
    await reply.type("text/html").sendFile(INDEX_FILE);
  });
};
