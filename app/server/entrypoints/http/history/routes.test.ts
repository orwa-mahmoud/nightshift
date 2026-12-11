import type { FastifyInstance } from "fastify";
import { stubAreaServices } from "../../../test/area-services.js";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { API_PATHS, AUTH, ERROR_CODES } from "../../../../contracts/api.js";
import type { ProjectHistory, UsageFilter, UsageOverview } from "../../../../contracts/history.js";
import { EMPTY_USAGE } from "../../../../contracts/history.js";
import type { HistoryQuery } from "../../../application/history/history-service.js";
import { configureHttpApp, createHttpApp } from "../server.js";

const KEY = "test-key-0123456789";
const PORT = 4848;
const HOST = `127.0.0.1:${String(PORT)}`;

const overview: UsageOverview = {
  total: { ...EMPTY_USAGE, input: 2520, output: 1000, workingSeconds: 9900 },
  byProject: [],
  byRun: [],
  byModel: [],
  byTeammate: [],
  models: [],
};
let asked: UsageFilter | undefined;
const history: HistoryQuery = {
  overview: (filter) => {
    asked = filter;
    return Promise.resolve(overview);
  },
  project: (projectId) =>
    Promise.resolve(projectId === "harbor"
      ? ({ projectId, name: "harbor", entries: [], condensed: null, subjects: [], usage: overview } satisfies ProjectHistory)
      : undefined),
};

describe("history routes", () => {
  let app: FastifyInstance;

  beforeEach(async () => {
    app = createHttpApp(false);
    await configureHttpApp(app, {
      key: KEY,
      port: () => PORT,
      uiRoot: "/nonexistent-ui",
      services: stubAreaServices({ history }),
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

  it("passes the period and the models it is asked for, and refuses a filter it cannot read", async () => {
    const headers = { host: HOST, [AUTH.headerName]: KEY };
    const filtered = await app.inject({ url: `${API_PATHS.usage}?from=100&to=200&model=claude-opus&model=claude-sonnet`, headers });
    expect(filtered.statusCode).toBe(200);
    expect(asked).toEqual({ from: 100, to: 200, models: ["claude-opus", "claude-sonnet"] });

    await app.inject({ url: `${API_PATHS.usage}?model=claude-opus`, headers });
    expect(asked).toEqual({ models: ["claude-opus"] });

    for (const query of ["from=yesterday", "from=200&to=100", "to=-5"]) {
      const refused = await app.inject({ url: `${API_PATHS.usage}?${query}`, headers });
      expect(refused.statusCode, query).toBe(400);
      expect(refused.json(), query).toMatchObject({ error: ERROR_CODES.invalidRequest });
    }
  });
});
