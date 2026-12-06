import { existsSync } from "node:fs";
import { join } from "node:path";
import fastifyStatic from "@fastify/static";
import Fastify, { type FastifyInstance, type FastifyServerOptions } from "fastify";
import { AUTH, ERROR_CODES } from "../../../contracts/api.js";
import type { AreaServices } from "./area.js";
import { HTTP_AREAS } from "./areas.js";
import { registerEventStream } from "./events.js";
import { createGuard, keyCookie, keysMatch } from "./guard.js";

const INDEX_FILE = "index.html";

/** The bare server: its logger is what every other part logs through. */
export const createHttpApp = (logger: FastifyServerOptions["logger"]): FastifyInstance =>
  Fastify({ logger: logger ?? false });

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
    request.log.error({ err: error, method: request.method, url: request.url }, "request failed");
    await reply.code(500).send({ error: ERROR_CODES.internal });
  });

  for (const area of HTTP_AREAS) area.register(app, options.services);
  registerEventStream(app, options.services.events);

  const hasUi = existsSync(join(options.uiRoot, INDEX_FILE));
  if (hasUi) await app.register(fastifyStatic, { root: options.uiRoot, index: INDEX_FILE, wildcard: false });

  app.setNotFoundHandler(async (request, reply) => {
    if (request.url.startsWith("/api/") || request.method !== "GET" || !hasUi) {
      await reply.code(404).send({ error: ERROR_CODES.notFound });
      return;
    }
    // Every screen is one page; the router in the browser picks the view.
    await reply.type("text/html").sendFile(INDEX_FILE);
  });
};
