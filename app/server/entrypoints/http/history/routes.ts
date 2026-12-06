import type { FastifyInstance } from "fastify";
import { API_PATHS, ERROR_CODES, HTTP_STATUS } from "../../../../contracts/api.js";
import type { HttpArea } from "../area.js";

export const historyArea: HttpArea = {
  id: "history",
  register(app: FastifyInstance, services) {
    app.get(API_PATHS.usage, async () => services.history.overview());

    app.get<{ Params: { projectId: string } }>(API_PATHS.projectHistory, async (request, reply) => {
      const history = await services.history.project(request.params.projectId);
      if (history === undefined) return reply.code(HTTP_STATUS.notFound).send({ error: ERROR_CODES.notFound });
      return history;
    });
  },
};
