import { mkdtemp, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import type { FastifyInstance } from "fastify";
import { afterEach, describe, expect, it } from "vitest";
import { AUTH, ERROR_CODES, HTTP_STATUS } from "../../../contracts/api.js";
import { AgentRequestError } from "../../application/agents/agents-service.js";
import { NoScreenError } from "../../application/chat/catalog-bridge.js";
import { ChatRequestError, UnknownSessionError } from "../../application/chat/chat-service.js";
import { NsCommandError } from "../../application/ns-command-error.js";
import { PluginMissingError } from "../../application/projects/project-commands.js";
import { ScheduleRequestError } from "../../application/schedules/schedule-commands.js";
import { FolderRequestError } from "../../domain/folders.js";
import { InvalidSettingsError } from "../../domain/settings.js";
import { stubAreaServices } from "../../test/area-services.js";
import { configureHttpApp, createHttpApp } from "./server.js";

const KEY = "test-key-0123456789";
const PORT = 4848;
const HOST = `127.0.0.1:${String(PORT)}`;
const HEADERS = { host: HOST, [AUTH.headerName]: KEY };

const withCode = (code: string): Error => Object.assign(new Error(code), { code });

/** Each failure a route can meet, and the answer the person's screen gets for it. */
const FAILURES: readonly { name: string; error: Error; status: number; body: Record<string, unknown> }[] = [
  { name: "settings", error: new InvalidSettingsError("theme", "neon"), status: HTTP_STATUS.badRequest, body: { error: ERROR_CODES.invalidSettings } },
  { name: "chat", error: new ChatRequestError("text is required"), status: HTTP_STATUS.badRequest, body: { error: ERROR_CODES.invalidRequest, detail: "text is required" } },
  { name: "schedule", error: new ScheduleRequestError("id is required"), status: HTTP_STATUS.badRequest, body: { error: ERROR_CODES.invalidRequest, detail: "id is required" } },
  { name: "folder", error: new FolderRequestError("name a folder"), status: HTTP_STATUS.badRequest, body: { error: ERROR_CODES.invalidRequest, detail: "name a folder" } },
  { name: "agent", error: new AgentRequestError("no agent called x"), status: HTTP_STATUS.badRequest, body: { error: ERROR_CODES.invalidRequest, detail: "no agent called x" } },
  {
    name: "ns",
    error: new NsCommandError(["plan", "add"], "/work", "plan: no plan called x\n", new Error("exit 1")),
    status: HTTP_STATUS.badRequest,
    body: { error: ERROR_CODES.invalidRequest, detail: "plan: no plan called x" },
  },
  {
    name: "ns-silent",
    error: new NsCommandError(["plan"], "/work", "  ", new Error("exit 1")),
    status: HTTP_STATUS.badRequest,
    body: { error: ERROR_CODES.invalidRequest, detail: "ns plan failed in /work: Error: exit 1" },
  },
  { name: "plugin", error: new PluginMissingError(), status: HTTP_STATUS.conflict, body: { error: ERROR_CODES.pluginMissing } },
  { name: "session", error: new UnknownSessionError("s9"), status: HTTP_STATUS.notFound, body: { error: ERROR_CODES.notFound } },
  { name: "screen", error: new NoScreenError(), status: HTTP_STATUS.conflict, body: { error: ERROR_CODES.noScreen } },
  { name: "too-large", error: withCode("FST_ERR_CTP_BODY_TOO_LARGE"), status: HTTP_STATUS.payloadTooLarge, body: { error: ERROR_CODES.imageTooLarge } },
  { name: "media", error: withCode("FST_ERR_CTP_INVALID_MEDIA_TYPE"), status: HTTP_STATUS.unsupportedMediaType, body: { error: ERROR_CODES.unsupportedImage } },
  { name: "unexpected", error: new Error("disk on fire"), status: HTTP_STATUS.internalError, body: { error: ERROR_CODES.internal } },
];

describe("the HTTP server", () => {
  let app: FastifyInstance;
  let uiRoot: string | undefined;

  const open = async (root = "/nonexistent-ui") => {
    app = createHttpApp(false);
    await configureHttpApp(app, { key: KEY, port: () => PORT, uiRoot: root, services: stubAreaServices() });
  };

  afterEach(async () => {
    await app.close();
    if (uiRoot !== undefined) await rm(uiRoot, { recursive: true, force: true });
    uiRoot = undefined;
  });

  it("answers each known failure with its own status and code, and anything else as the server's fault", async () => {
    await open();
    for (const failure of FAILURES) {
      app.get(`/api/test/${failure.name}`, () => Promise.reject(failure.error));
    }
    for (const failure of FAILURES) {
      const response = await app.inject({ url: `/api/test/${failure.name}`, headers: HEADERS });
      expect({ name: failure.name, status: response.statusCode, body: response.json<unknown>() }).toEqual({ name: failure.name, status: failure.status, body: failure.body });
    }
  });

  it("serves the screen's page at any address outside the API once the screens are built", async () => {
    uiRoot = await mkdtemp(join(tmpdir(), "nightshift-ui-"));
    await writeFile(join(uiRoot, "index.html"), "<!doctype html><title>Nightshift</title>");
    await open(uiRoot);
    const page = await app.inject({ url: "/projects/p1/runs/r1", headers: HEADERS });
    expect(page.statusCode).toBe(200);
    expect(page.headers["content-type"]).toContain("text/html");
    expect(page.body).toContain("<title>Nightshift</title>");
    const api = await app.inject({ url: "/api/no-such-thing", headers: HEADERS });
    expect(api.statusCode).toBe(404);
    expect(api.json()).toEqual({ error: ERROR_CODES.notFound });
    expect((await app.inject({ method: "POST", url: "/projects", headers: HEADERS })).statusCode).toBe(404);
  });

  it("has no page to serve before the screens are built", async () => {
    await open();
    const page = await app.inject({ url: "/projects", headers: HEADERS });
    expect(page.statusCode).toBe(404);
    expect(page.json()).toEqual({ error: ERROR_CODES.notFound });
  });

  it("takes the key out of the opening link into a cookie, and keeps the rest of the address", async () => {
    await open();
    const opened = await app.inject({ url: `/projects?${AUTH.queryParam}=${KEY}&tab=runs`, headers: { host: HOST } });
    expect(opened.statusCode).toBe(303);
    expect(opened.headers.location).toBe("/projects?tab=runs");
    expect(opened.headers["set-cookie"]).toContain(`${AUTH.cookieName}=${KEY}`);
    const guessed = await app.inject({ url: `/projects?${AUTH.queryParam}=wrong`, headers: { host: HOST } });
    expect(guessed.statusCode).toBe(303);
    expect(guessed.headers["set-cookie"]).toBeUndefined();
  });
});
