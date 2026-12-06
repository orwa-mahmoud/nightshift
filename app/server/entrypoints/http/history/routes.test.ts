import type { FastifyInstance } from "fastify";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { API_PATHS, AUTH, ERROR_CODES } from "../../../../contracts/api.js";
import type { ProjectHistory, UsageOverview } from "../../../../contracts/history.js";
import { EMPTY_USAGE } from "../../../../contracts/history.js";
import { EventHub } from "../../../application/event-hub.js";
import type { HistoryQuery } from "../../../application/history/history-service.js";
import type { ProjectsQuery } from "../../../application/projects/projects-service.js";
import { SettingsService, type SettingsStore } from "../../../application/settings/settings-service.js";
import { configureHttpApp, createHttpApp } from "../server.js";

const KEY = "test-key-0123456789";
const PORT = 4848;
const HOST = `127.0.0.1:${PORT}`;
const silent = { info: () => undefined, warn: () => undefined, error: () => undefined };

const overview: UsageOverview = {
  total: { ...EMPTY_USAGE, input: 2520, output: 1000, workingSeconds: 9900 },
  byProject: [],
  byRun: [],
  byModel: [],
  byTeammate: [],
};
const history: HistoryQuery = {
  overview: async () => overview,
  project: async (projectId) =>
    projectId === "harbor"
      ? ({ projectId, name: "harbor", entries: [], condensed: null, subjects: [], usage: overview } satisfies ProjectHistory)
      : undefined,
};
const projects: ProjectsQuery = { list: () => ({ listPath: "/tmp/projects.md", projects: [] }) };
const emptyStore: SettingsStore = {
  readSettings: async () => undefined,
  writeSettings: async () => undefined,
  readBackground: async () => undefined,
  writeBackground: async () => undefined,
  removeBackground: async () => undefined,
};

describe("history routes", () => {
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
        history,
      },
    });
  });

  afterEach(async () => {
    await app.close();
  });

  it("serves usage and one project's history, and refuses an unknown project", async () => {
    const headers = { host: HOST, [AUTH.headerName]: KEY };
    const usage = await app.inject({ url: API_PATHS.usage, headers });
    const project = await app.inject({ url: "/api/projects/harbor/history", headers });
    const missing = await app.inject({ url: "/api/projects/no-such-project/history", headers });

    expect(usage.statusCode).toBe(200);
    expect(usage.json()).toMatchObject({ total: { input: 2520, output: 1000, workingSeconds: 9900 } });
    expect(project.statusCode).toBe(200);
    expect(project.json()).toMatchObject({ projectId: "harbor", name: "harbor" });
    expect(missing.statusCode).toBe(404);
    expect(missing.json()).toEqual({ error: ERROR_CODES.notFound });
  });
});