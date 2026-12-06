import type { FastifyInstance } from "fastify";
import type { ScheduleFields, ScheduleTarget, SchedulesResponse } from "../../../../contracts/schedules.js";
import { SCHEDULE_PATHS, SCHEDULE_SCOPES } from "../../../../contracts/schedules.js";
import { ScheduleRequestError } from "../../../application/schedules/schedule-commands.js";
import type { HttpArea } from "../area.js";
import { HTTP_STATUS } from "../../../../contracts/api.js";

interface Body {
  readonly target?: unknown;
  readonly id?: unknown;
  readonly fields?: unknown;
  readonly until?: unknown;
}

const targetOf = (body: Body): ScheduleTarget => {
  const target = (body.target ?? {}) as Record<string, unknown>;
  if (target["scope"] === SCHEDULE_SCOPES.person) return { scope: "person" };
  if (target["scope"] === SCHEDULE_SCOPES.project && typeof target["projectId"] === "string") return { scope: "project", projectId: target["projectId"] };
  throw new ScheduleRequestError("target must name the person, or a project by its id");
};

const idOf = (body: Body): string => {
  if (typeof body.id !== "string") throw new ScheduleRequestError("id is required");
  return body.id;
};

const fieldsOf = (body: Body): ScheduleFields => {
  if (body.fields === undefined) return {};
  if (typeof body.fields !== "object" || body.fields === null) throw new ScheduleRequestError("fields must be an object");
  return body.fields as ScheduleFields;
};

export const schedulesArea: HttpArea = {
  id: "schedules",
  register(app: FastifyInstance, services) {
    app.get(SCHEDULE_PATHS.schedules, async (): Promise<SchedulesResponse> => ({
      schedules: services.scheduler.summaries(),
      problems: services.scheduler.problems(),
      runsOnlyWhileAppIsOpen: true,
    }));
    app.post(SCHEDULE_PATHS.runs, async (request) => {
      const body = (request.body ?? {}) as Body;
      return { runs: await services.schedules.runs(targetOf(body), idOf(body)) };
    });
    app.post(SCHEDULE_PATHS.schedules, async (request, reply) => {
      const body = (request.body ?? {}) as Body;
      await services.schedules.add(targetOf(body), fieldsOf(body));
      return reply.code(HTTP_STATUS.created).send({ schedules: services.scheduler.summaries() });
    });
    app.post(SCHEDULE_PATHS.action("change"), async (request) => {
      const body = (request.body ?? {}) as Body;
      await services.schedules.change(targetOf(body), idOf(body), fieldsOf(body));
      return { schedules: services.scheduler.summaries() };
    });
    app.post(SCHEDULE_PATHS.action("pause"), async (request) => {
      const body = (request.body ?? {}) as Body;
      if (body.until !== undefined && typeof body.until !== "string") throw new ScheduleRequestError("until must be a day, YYYY-MM-DD");
      await services.schedules.pause(targetOf(body), idOf(body), body.until);
      return { schedules: services.scheduler.summaries() };
    });
    app.post(SCHEDULE_PATHS.action("resume"), async (request) => {
      const body = (request.body ?? {}) as Body;
      await services.schedules.resume(targetOf(body), idOf(body));
      return { schedules: services.scheduler.summaries() };
    });
    app.post(SCHEDULE_PATHS.action("remove"), async (request) => {
      const body = (request.body ?? {}) as Body;
      await services.schedules.remove(targetOf(body), idOf(body));
      return { schedules: services.scheduler.summaries() };
    });
    app.post(SCHEDULE_PATHS.action("run"), async (request, reply) => {
      const body = (request.body ?? {}) as Body;
      await services.schedules.runNow(targetOf(body), idOf(body));
      return reply.code(HTTP_STATUS.accepted).send({ schedules: services.scheduler.summaries() });
    });
  },
};
