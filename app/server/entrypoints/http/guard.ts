import { timingSafeEqual } from "node:crypto";
import type { FastifyReply, FastifyRequest } from "fastify";
import { AUTH, ERROR_CODES, HTTP_STATUS } from "../../../contracts/api.js";
import { CHAT_PATHS } from "../../../contracts/chat.js";

const LOCAL_NAMES = ["127.0.0.1", "localhost"] as const;
const API_PREFIX = "/api/";
const PAGE_METHODS: readonly string[] = ["GET", "HEAD"];

/**
 * A browser opening the app's page in its own tab, from a link in another app or a typed address. It
 * reads nothing and changes nothing; every call the page then makes is checked as usual.
 */
const opensPage = (request: FastifyRequest): boolean =>
  PAGE_METHODS.includes(request.method)
  && request.headers["sec-fetch-mode"] === "navigate"
  && request.headers["sec-fetch-dest"] === "document"
  && !request.url.startsWith(API_PREFIX);

export const allowedHosts = (port: number): readonly string[] => LOCAL_NAMES.map((name) => `${name}:${String(port)}`);
export const allowedOrigins = (port: number): readonly string[] => allowedHosts(port).map((host) => `http://${host}`);
/** The app's own address, which a request's path is read against. */
export const appOrigin = (port: number): string => `http://${LOCAL_NAMES[0]}:${String(port)}`;

export const keysMatch = (given: string | undefined, expected: string): boolean => {
  if (given === undefined) return false;
  const a = Buffer.from(given);
  const b = Buffer.from(expected);
  return a.length === b.length && timingSafeEqual(a, b);
};

export const cookieValue = (header: string | undefined, name: string): string | undefined => {
  if (header === undefined) return undefined;
  for (const part of header.split(";")) {
    const [key, ...rest] = part.trim().split("=");
    if (key === name) return decodeURIComponent(rest.join("="));
  }
  return undefined;
};

/**
 * Every request must name this computer as its host (no other name can reach the server through a
 * DNS trick) and must not come from another site, except a tab opening the app's page. `/api/` also needs the private key, from the
 * cookie the first visit sets or from the header.
 */
export const createGuard = (port: () => number, key: string) => {
  return async (request: FastifyRequest, reply: FastifyReply): Promise<void> => {
    const currentPort = port();
    if (!allowedHosts(currentPort).includes(request.headers.host ?? "")) {
      await reply.code(HTTP_STATUS.forbidden).send({ error: ERROR_CODES.forbiddenHost });
      return;
    }
    const origin = request.headers.origin;
    const fetchSite = request.headers["sec-fetch-site"];
    if ((origin !== undefined && !allowedOrigins(currentPort).includes(origin)) || (fetchSite === "cross-site" && !opensPage(request))) {
      await reply.code(HTTP_STATUS.forbidden).send({ error: ERROR_CODES.forbiddenOrigin });
      return;
    }
    if (!request.url.startsWith(API_PREFIX)) return;
    // A session's MCP endpoint checks that session's own token instead of the app's key.
    if (request.url.startsWith(CHAT_PATHS.mcpPrefix)) return;
    const headerKey = request.headers[AUTH.headerName];
    const given = typeof headerKey === "string" ? headerKey : cookieValue(request.headers.cookie, AUTH.cookieName);
    if (!keysMatch(given, key)) {
      await reply.code(HTTP_STATUS.unauthorized).send({ error: ERROR_CODES.unauthorized });
    }
  };
};

/** The cookie the first visit gets: readable by no script, sent to this server only. */
export const keyCookie = (key: string): string =>
  `${AUTH.cookieName}=${encodeURIComponent(key)}; HttpOnly; SameSite=Strict; Path=/`;
