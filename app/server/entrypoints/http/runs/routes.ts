import type { FastifyInstance, FastifyReply } from "fastify";
import { ERROR_CODES, HTTP_STATUS } from "../../../../contracts/api.js";
import { RUN_ERROR_CODES, RUN_PATHS } from "../../../../contracts/runs.js";
import { TIMELINE_PATH } from "../../../../contracts/timeline.js";
import { InvalidRunActionError, parseMessage, parseStart, parseStop } from "../../../domain/runs/actions.js";
import { RunActionFailed, RunNotFoundError } from "../../../application/runs/runs-service.js";
import type { HttpArea } from "../area.js";

const fail = (reply: FastifyReply, error: unknown): FastifyReply | undefined => {
  if (error instanceof RunNotFoundError) return reply.code(HTTP_STATUS.notFound).send({ error: ERROR_CODES.notFound });
  if (error instanceof InvalidRunActionError) return reply.code(HTTP_STATUS.badRequest).send({ error: RUN_ERROR_CODES.invalidAction });
  if (error instanceof RunActionFailed) return reply.code(HTTP_STATUS.conflict).send({ error: error.code });
  return undefined;
};

const guard = async (reply: FastifyReply, work: () => Promise<unknown>): Promise<unknown> => {
  try {
    return await work();
  } catch (error) {
    const sent = fail(reply, error);
    if (sent !== undefined) return sent;
    throw error;
  }
};

export const runsArea: HttpArea = {
  id: "runs",
  register(app: FastifyInstance, services) {
    app.get<{ Params: { projectId: string } }>(RUN_PATHS.runs, async (request, reply) =>
      guard(reply, () => services.runs.list(request.params.projectId)),
    );

    app.post<{ Params: { projectId: string } }>(RUN_PATHS.runs, async (request, reply) =>
      guard(reply, () => services.runs.start(request.params.projectId, parseStart(request.body))),
    );

    app.get<{ Params: { projectId: string; runId: string } }>(RUN_PATHS.run, async (request, reply) =>
      guard(reply, () => services.runs.get(request.params.projectId, request.params.runId)),
    );

    app.get<{ Params: { projectId: string; runId: string } }>(TIMELINE_PATH, async (request, reply) =>
      guard(reply, () => services.runs.timeline(request.params.projectId, request.params.runId)),
    );

    app.get<{ Params: { projectId: string; runId: string } }>(RUN_PATHS.diff, async (request, reply) =>
      guard(reply, () => services.runs.diff(request.params.projectId, request.params.runId)),
    );

    app.get<{ Params: { projectId: string; runId: string; receiptId: string } }>(RUN_PATHS.receipt, async (request, reply) =>
      guard(reply, () => services.runs.receipt(request.params.projectId, request.params.runId, request.params.receiptId)),
    );

    app.get<{ Params: { projectId: string; runId: string; evidenceId: string } }>(RUN_PATHS.evidence, async (request, reply) =>
      guard(reply, () => services.runs.evidence(request.params.projectId, request.params.runId, request.params.evidenceId)),
    );

    app.get<{ Params: { projectId: string; runId: string; "*": string } }>(RUN_PATHS.image, async (request, reply) => {
      const params = request.params;
      return guard(reply, async () => {
        const image = await services.runs.image(params.projectId, params.runId, params["*"]);
        // An SVG opened on its own runs no script and loads nothing: the policy allows inline styles only.
        return reply
          .type(image.type)
          .header("content-security-policy", "default-src 'none'; style-src 'unsafe-inline'; img-src data:")
          .header("x-content-type-options", "nosniff")
          .header("cache-control", "no-cache")
          .send(image.bytes);
      });
    });

    app.post<{ Params: { projectId: string; runId: string } }>(RUN_PATHS.stop, async (request, reply) =>
      guard(reply, () => services.runs.stop(request.params.projectId, request.params.runId, parseStop(request.body))),
    );

    app.post<{ Params: { projectId: string; runId: string } }>(RUN_PATHS.message, async (request, reply) =>
      guard(reply, () => services.runs.message(request.params.projectId, request.params.runId, parseMessage(request.body))),
    );
  },
};
