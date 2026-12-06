import type { FastifyInstance } from "fastify";
import { API_PATHS } from "../../../contracts/api.js";
import type { EventHub } from "../../application/event-hub.js";

/** A comment line keeps proxies and browsers from closing an idle stream. */
export const KEEP_ALIVE_MS = 25_000;

export const registerEventStream = (app: FastifyInstance, events: EventHub): void => {
  app.get(API_PATHS.events, (request, reply) => {
    reply.hijack();
    const raw = reply.raw;
    raw.writeHead(200, {
      "content-type": "text/event-stream; charset=utf-8",
      "cache-control": "no-store",
      connection: "keep-alive",
    });
    raw.write(": connected\n\n");
    const unsubscribe = events.subscribe((event) => {
      raw.write(`event: ${event.type}\ndata: ${JSON.stringify(event)}\n\n`);
    });
    const keepAlive = setInterval(() => raw.write(": keep-alive\n\n"), KEEP_ALIVE_MS);
    request.raw.on("close", () => {
      clearInterval(keepAlive);
      unsubscribe();
    });
  });
};
