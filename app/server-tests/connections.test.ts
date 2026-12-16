import { mkdtemp, rm } from "node:fs/promises";
import { Agent, get } from "node:http";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { afterEach, describe, expect, it } from "vitest";
import { API_PATHS, AUTH } from "../contracts/api.js";
import { pluginRoot, registerProjects, type RunningServer, startServer } from "./support/server.js";

const ROUNDS = 40;
const TOGETHER = 6;
const LONGEST_MS = 4000;

/** One request over a connection `agent` keeps open, as a browser does; its status, or "stuck" when no answer came in time. */
const ask = (server: RunningServer, agent: Agent): Promise<number | "stuck"> =>
  new Promise((resolve, reject) => {
    const request = get(`${server.url}${API_PATHS.plugin}`, { agent, headers: { [AUTH.headerName]: server.key } }, (response) => {
      response.resume();
      response.on("end", () => { resolve(response.statusCode ?? 0); });
    });
    request.setTimeout(LONGEST_MS, () => { request.destroy(); resolve("stuck"); });
    request.on("error", reject);
  });

describe("many requests at once", () => {
  let root: string | undefined;
  let app: RunningServer | undefined;
  const agents: Agent[] = [];

  afterEach(async () => {
    for (const agent of agents) agent.destroy();
    await app?.close();
    if (root !== undefined) await rm(root, { recursive: true, force: true });
  });

  it("answers every one, however many connections a browser opens together and keeps", async () => {
    root = await mkdtemp(join(tmpdir(), "nightshift-connections-"));
    const server = await startServer({ HOME: root, XDG_CONFIG_HOME: await registerProjects(root, []), NIGHTSHIFT_PLUGIN_ROOT: pluginRoot });
    app = server;
    for (let round = 0; round < ROUNDS; round += 1) {
      const agent = new Agent({ keepAlive: true });
      agents.push(agent);
      expect(await Promise.all(Array.from({ length: TOGETHER }, () => ask(server, agent)))).toEqual(Array.from({ length: TOGETHER }, () => 200));
    }
  }, 60_000);
});
