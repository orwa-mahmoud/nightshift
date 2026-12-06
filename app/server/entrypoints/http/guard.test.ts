import type { FastifyInstance } from "fastify";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { API_PATHS, AUTH, ERROR_CODES } from "../../../contracts/api.js";
import { EventHub } from "../../application/event-hub.js";
import type { ProjectsQuery } from "../../application/projects/projects-service.js";
import { SettingsService, type SettingsStore } from "../../application/settings/settings-service.js";
import { ChatService } from "../../application/chat/chat-service.js";
import { CatalogBridge } from "../../application/chat/catalog-bridge.js";
import { configureHttpApp, createHttpApp } from "./server.js";

const KEY = "test-key-0123456789";
const PORT = 4848;
const HOST = `127.0.0.1:${PORT}`;

const projects: ProjectsQuery = { list: () => ({ listPath: "/tmp/projects.md", projects: [] }) };
const emptyStore: SettingsStore = {
  readSettings: async () => undefined,
  writeSettings: async () => undefined,
  readBackground: async () => undefined,
  writeBackground: async () => undefined,
  removeBackground: async () => undefined,
};
const silent = { info: () => undefined, warn: () => undefined, error: () => undefined };

describe("the local server's guard", () => {
  let app: FastifyInstance;

  beforeEach(async () => {
    app = createHttpApp(false);
    await configureHttpApp(app, {
      key: KEY,
      port: () => PORT,
      uiRoot: "/nonexistent-ui",
      services: {
        projects,
        plugin: { locate: async () => ({ installed: false }) },
        events: new EventHub(),
        settings: new SettingsService(emptyStore, silent),
        chat: new ChatService({
          connectors: [],
          store: { list: async () => [], save: async () => undefined, appendTranscript: async () => undefined, readTranscript: async () => undefined },
          events: new EventHub(),
          logger: silent,
          now: () => new Date(),
          folderFor: () => undefined,
          mcpUrlFor: () => "",
        }),
        bridge: new CatalogBridge(new EventHub()),
      },
    });
  });

  afterEach(async () => {
    await app.close();
  });

  it("refuses a request without the key", async () => {
    const response = await app.inject({ url: API_PATHS.projects, headers: { host: HOST } });
    expect(response.statusCode).toBe(401);
    expect(response.json()).toEqual({ error: ERROR_CODES.unauthorized });
  });

  it("answers with the key in the header or the cookie", async () => {
    const byHeader = await app.inject({ url: API_PATHS.projects, headers: { host: HOST, [AUTH.headerName]: KEY } });
    const byCookie = await app.inject({ url: API_PATHS.projects, headers: { host: HOST, cookie: `${AUTH.cookieName}=${KEY}` } });
    expect(byHeader.statusCode).toBe(200);
    expect(byCookie.statusCode).toBe(200);
  });

  it("refuses a wrong key", async () => {
    const response = await app.inject({ url: API_PATHS.projects, headers: { host: HOST, [AUTH.headerName]: "wrong" } });
    expect(response.statusCode).toBe(401);
  });

  it("refuses another web page, even with the key", async () => {
    const otherOrigin = await app.inject({
      url: API_PATHS.projects,
      headers: { host: HOST, origin: "https://evil.example", [AUTH.headerName]: KEY },
    });
    const crossSite = await app.inject({
      url: API_PATHS.projects,
      headers: { host: HOST, "sec-fetch-site": "cross-site", [AUTH.headerName]: KEY },
    });
    expect(otherOrigin.statusCode).toBe(403);
    expect(otherOrigin.json()).toEqual({ error: ERROR_CODES.forbiddenOrigin });
    expect(crossSite.statusCode).toBe(403);
  });

  it("refuses a host name that is not this computer", async () => {
    const response = await app.inject({ url: API_PATHS.projects, headers: { host: `attacker.example:${PORT}`, [AUTH.headerName]: KEY } });
    expect(response.statusCode).toBe(403);
    expect(response.json()).toEqual({ error: ERROR_CODES.forbiddenHost });
  });

  it("moves the key from the link into a cookie and out of the address bar", async () => {
    const response = await app.inject({ url: `/?${AUTH.queryParam}=${KEY}`, headers: { host: HOST } });
    expect(response.statusCode).toBe(303);
    expect(response.headers.location).toBe("/");
    expect(String(response.headers["set-cookie"])).toContain(`${AUTH.cookieName}=${KEY}`);
    expect(String(response.headers["set-cookie"])).toContain("HttpOnly");
    expect(String(response.headers["set-cookie"])).toContain("SameSite=Strict");
  });

  it("sets no cookie for a wrong key in the link", async () => {
    const response = await app.inject({ url: `/runs?${AUTH.queryParam}=wrong`, headers: { host: HOST } });
    expect(response.statusCode).toBe(303);
    expect(response.headers.location).toBe("/runs");
    expect(response.headers["set-cookie"]).toBeUndefined();
  });
});
