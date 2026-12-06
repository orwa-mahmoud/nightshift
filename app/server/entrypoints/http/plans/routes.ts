import type { FastifyInstance, FastifyReply } from "fastify";
import { ERROR_CODES } from "../../../../contracts/api.js";
import { PLAN_PATHS } from "../../../../contracts/plans.js";
import { PlansError, plansHttpStatus } from "../../../domain/plans/errors.js";
import type { HttpArea } from "../area.js";

const respond = async (reply: FastifyReply, work: () => Promise<unknown>): Promise<unknown> => {
  try {
    return await work();
  } catch (error) {
    if (error instanceof PlansError) return reply.code(plansHttpStatus(error.code)).send({ error: error.code });
    throw error;
  }
};

const param = (params: unknown, key: string): string => {
  const value = typeof params === "object" && params !== null ? (params as Record<string, unknown>)[key] : undefined;
  if (typeof value !== "string" || value === "") throw new PlansError(ERROR_CODES.invalidRequest);
  return value;
};

export const plansArea: HttpArea = {
  id: "plans",
  register(app: FastifyInstance, services) {
    const { plans } = services;

    app.get(PLAN_PATHS.plans, async (request, reply) => respond(reply, async () => ({ plans: await plans.plans(param(request.params, "projectId")) })));

    app.get(PLAN_PATHS.plan, async (request, reply) =>
      respond(reply, async () => ({ plan: await plans.plan(param(request.params, "projectId"), param(request.params, "planKey")) })),
    );

    app.post(PLAN_PATHS.plans, async (request, reply) =>
      respond(reply, async () => ({ plan: await plans.createPlan(param(request.params, "projectId"), request.body) })),
    );

    app.get(PLAN_PATHS.templates, async (request, reply) =>
      respond(reply, async () => ({ templates: await plans.templates(param(request.params, "projectId")) })),
    );

    app.get(PLAN_PATHS.decisions, async (request, reply) =>
      respond(reply, async () => ({ decisions: await plans.decisions(param(request.params, "projectId")) })),
    );

    app.post(PLAN_PATHS.decision, async (request, reply) =>
      respond(reply, async () => ({
        decision: await plans.answer(param(request.params, "projectId"), param(request.params, "decisionId"), request.body),
      })),
    );

    app.get(PLAN_PATHS.workers, async (request, reply) =>
      respond(reply, async () => ({ workers: await plans.workers(param(request.params, "projectId")) })),
    );

    app.post(PLAN_PATHS.workers, async (request, reply) =>
      respond(reply, async () => ({ workers: await plans.setWorkers(param(request.params, "projectId"), request.body) })),
    );

    app.post(PLAN_PATHS.assignment, async (request, reply) =>
      respond(reply, async () => ({
        plan: await plans.setPlanAssignment(param(request.params, "projectId"), param(request.params, "planKey"), param(request.params, "itemId"), request.body),
      })),
    );

    app.post(PLAN_PATHS.runAssignment, async (request, reply) =>
      respond(reply, async () => ({
        assignment: await plans.setRunAssignment(param(request.params, "projectId"), param(request.params, "runName"), param(request.params, "itemId"), request.body),
      })),
    );

    app.post(PLAN_PATHS.planItems, async (request, reply) =>
      respond(reply, async () => ({ plans: await plans.moveItem(param(request.params, "projectId"), request.body) })),
    );

    app.post(PLAN_PATHS.planRecords, async (request, reply) =>
      respond(reply, async () => ({ plan: await plans.recordPlan(param(request.params, "projectId"), request.body) })),
    );
  },
};
