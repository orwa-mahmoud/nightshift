import type { FastifyInstance } from "fastify";
import { z } from "zod";
import { API_PATHS, ERROR_CODES, HTTP_STATUS } from "../../../../contracts/api.js";
import { USAGE_QUERY, type UsageFilter } from "../../../../contracts/history.js";
import type { HttpArea } from "../area.js";

const epochSeconds = z.coerce.number().int().nonnegative();
const usageQuery = z.object({
  [USAGE_QUERY.from]: epochSeconds.optional(),
  [USAGE_QUERY.to]: epochSeconds.optional(),
  [USAGE_QUERY.model]: z.union([z.string().min(1), z.array(z.string().min(1))]).optional(),
});

/** The filter a usage request asks for, or the reason it cannot be read. */
export const usageFilterOf = (query: unknown): { filter: UsageFilter } | { problem: string } => {
  const parsed = usageQuery.safeParse(query);
  if (!parsed.success) return { problem: z.prettifyError(parsed.error) };
  const { from, to, model } = parsed.data;
  if (from !== undefined && to !== undefined && from >= to) return { problem: `${USAGE_QUERY.from} (${String(from)}) must come before ${USAGE_QUERY.to} (${String(to)})` };
  return {
    filter: {
      ...(from === undefined ? {} : { from }),
      ...(to === undefined ? {} : { to }),
      ...(model === undefined ? {} : { models: typeof model === "string" ? [model] : model }),
    },
  };
};

export const historyArea: HttpArea = {
  id: "history",
  register(app: FastifyInstance, services) {
    app.get(API_PATHS.usage, async (request, reply) => {
      const asked = usageFilterOf(request.query);
      if ("problem" in asked) return reply.code(HTTP_STATUS.badRequest).send({ error: ERROR_CODES.invalidRequest, detail: asked.problem });
      return services.history.overview(asked.filter);
    });

    app.get<{ Params: { projectId: string } }>(API_PATHS.projectHistory, async (request, reply) => {
      const history = await services.history.project(request.params.projectId);
      if (history === undefined) return reply.code(HTTP_STATUS.notFound).send({ error: ERROR_CODES.notFound });
      return history;
    });
  },
};
