import type { FastifyInstance } from "fastify";
import { AgentRequestError } from "../../../application/agents/agents-service.js";
import type { HttpArea } from "../area.js";

/** The key travels only in this request's body, into the keychain; no response or log carries it. */
export const agentsArea: HttpArea = {
  id: "agents",
  register(app: FastifyInstance, services) {
    app.get("/api/agents", () => Promise.resolve(services.agents.overview()));
    app.get<{ Params: { host: string } }>("/api/agents/:host", async (request) => services.agents.agent(request.params.host));
    app.put<{ Params: { host: string } }>("/api/agents/:host/key", async (request) => {
      const key = (request.body as { key?: unknown } | undefined)?.key;
      if (typeof key !== "string") throw new AgentRequestError("key is required");
      return services.agents.saveKey(request.params.host, key);
    });
    app.delete<{ Params: { host: string } }>("/api/agents/:host/key", async (request) => services.agents.removeKey(request.params.host));
    app.post<{ Params: { host: string } }>("/api/agents/:host/plugin", async (request) => services.agents.installPlugin(request.params.host));
  },
};
