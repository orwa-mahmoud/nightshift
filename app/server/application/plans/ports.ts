import type { Decision, ItemAssignment, Plan, WorkerDefaults } from "../../../contracts/plans.js";

export interface CommandResult {
  readonly ok: boolean;
  readonly stderr: string;
}

/** The plan, decision and worker files of one project. */
export interface PlanRecords {
  plans(projectPath: string): Promise<readonly Plan[]>;
  decisions(projectPath: string): Promise<readonly Decision[]>;
  workers(projectPath: string): Promise<WorkerDefaults>;
  template(pluginRoot: string): Promise<string | null>;
  assignment(projectPath: string, target: { readonly planKey?: string; readonly run?: string; readonly itemId: string }): Promise<ItemAssignment | undefined>;
}

/** One `ns` command, in the project, through the installed plugin. */
export interface PlanRunner {
  run(pluginRoot: string, args: readonly string[], cwd: string): Promise<CommandResult>;
}
