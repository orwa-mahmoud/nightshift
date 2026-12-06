import { ERROR_CODES } from "../../../contracts/api.js";
import type { ContractTemplate, Decision, ItemAssignment, Plan, WorkerDefaults } from "../../../contracts/plans.js";
import { PROJECT_STATES } from "../../../contracts/projects.js";
import {
  assignmentArgs,
  decisionArgs,
  parseAssignment,
  parseDecisionAnswer,
  parsePlanMove,
  parsePlanName,
  parsePlanRecord,
  parseRoleUpdate,
  planKeyOf,
  planMoveArgs,
  planNewArgs,
  planRecordArgs,
  roleArgs,
} from "../../domain/plans/commands.js";
import { PlansError } from "../../domain/plans/errors.js";
import type { Logger, PluginLocator } from "../ports.js";
import type { ProjectsQuery } from "../projects/projects-service.js";
import type { PlanRecords, PlanRunner } from "./ports.js";

interface Dependencies {
  readonly projects: ProjectsQuery;
  readonly plugin: PluginLocator;
  readonly logger: Logger;
  readonly records: PlanRecords;
  readonly run: PlanRunner["run"];
}

/**
 * Plans, decisions and who does the work. Reads the files. Every change goes through `ns`,
 * then the files are read again.
 */
export class PlansService {
  readonly #deps: Dependencies;

  constructor(deps: Dependencies) {
    this.#deps = deps;
  }

  async plans(projectId: string): Promise<readonly Plan[]> {
    return this.#deps.records.plans(this.#project(projectId));
  }

  async plan(projectId: string, planKey: string): Promise<Plan> {
    const plan = (await this.plans(projectId)).find((entry) => entry.key === planKey);
    if (plan === undefined) throw new PlansError(ERROR_CODES.notFound);
    return plan;
  }

  async templates(projectId: string): Promise<readonly ContractTemplate[]> {
    this.#project(projectId);
    const status = await this.#deps.plugin.locate();
    if (!status.installed) return [];
    const text = await this.#deps.records.template(status.root);
    if (text === null) return [];
    return [{ id: "punch-list", source: "shipped", text }];
  }

  async decisions(projectId: string): Promise<readonly Decision[]> {
    const decisions = await this.#deps.records.decisions(this.#project(projectId));
    return decisions.filter((decision) => decision.status === "open" && !decision.notice);
  }

  async workers(projectId: string): Promise<WorkerDefaults> {
    return this.#deps.records.workers(this.#project(projectId));
  }

  async setWorkers(projectId: string, body: unknown): Promise<WorkerDefaults> {
    const project = this.#project(projectId);
    await this.#exec(project, roleArgs(project, parseRoleUpdate(body)));
    return this.#deps.records.workers(project);
  }

  async createPlan(projectId: string, body: unknown): Promise<Plan> {
    const project = this.#project(projectId);
    const name = parsePlanName(body);
    await this.#exec(project, planNewArgs(project, name));
    const plan = (await this.#deps.records.plans(project)).find((entry) => entry.key === planKeyOf(name));
    if (plan === undefined) throw new PlansError(ERROR_CODES.nsRefused);
    return plan;
  }

  async setPlanAssignment(projectId: string, planKey: string, itemId: string, body: unknown): Promise<Plan> {
    const project = this.#project(projectId);
    const plan = (await this.#deps.records.plans(project)).find((entry) => entry.key === planKey);
    if (plan === undefined) throw new PlansError(ERROR_CODES.nsRefused);
    await this.#exec(project, assignmentArgs(project, { plan: plan.name }, itemId, parseAssignment(body)));
    const updated = (await this.#deps.records.plans(project)).find((entry) => entry.key === planKey);
    if (updated === undefined) throw new PlansError(ERROR_CODES.nsRefused);
    return updated;
  }

  async setRunAssignment(projectId: string, run: string, itemId: string, body: unknown): Promise<ItemAssignment> {
    const project = this.#project(projectId);
    await this.#exec(project, assignmentArgs(project, { run }, itemId, parseAssignment(body)));
    const assignment = await this.#deps.records.assignment(project, { run, itemId });
    if (assignment === undefined) throw new PlansError(ERROR_CODES.nsRefused);
    return assignment;
  }

  async moveItem(projectId: string, body: unknown): Promise<readonly Plan[]> {
    const project = this.#project(projectId);
    await this.#exec(project, planMoveArgs(project, parsePlanMove(body)));
    return this.#deps.records.plans(project);
  }

  async recordPlan(projectId: string, body: unknown): Promise<Plan> {
    const project = this.#project(projectId);
    const update = parsePlanRecord(body);
    await this.#exec(project, planRecordArgs(project, update));
    const plan = (await this.#deps.records.plans(project)).find((entry) => entry.key === planKeyOf(update.plan));
    if (plan === undefined) throw new PlansError(ERROR_CODES.nsRefused);
    return plan;
  }

  async answer(projectId: string, decisionId: string, body: unknown): Promise<Decision> {
    const project = this.#project(projectId);
    await this.#exec(project, decisionArgs(project, decisionId, parseDecisionAnswer(body)));
    const decision = (await this.#deps.records.decisions(project)).find((entry) => entry.id === decisionId);
    if (decision === undefined) throw new PlansError(ERROR_CODES.nsRefused);
    return decision;
  }

  #project(projectId: string): string {
    const project = this.#deps.projects.list().projects.find((entry) => entry.id === projectId);
    if (project === undefined || project.state !== PROJECT_STATES.ready) throw new PlansError(ERROR_CODES.unknownProject);
    return project.path;
  }

  async #exec(project: string, args: readonly string[]): Promise<void> {
    const status = await this.#deps.plugin.locate();
    if (!status.installed) throw new PlansError(ERROR_CODES.pluginMissing);
    const result = await this.#deps.run(status.root, args, project);
    if (!result.ok) {
      this.#deps.logger.error({ args, cwd: project, stderr: result.stderr }, "ns refused a plans command");
      throw new PlansError(ERROR_CODES.nsRefused);
    }
  }
}
