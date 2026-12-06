import type { PlanRunner } from "../../application/plans/ports.js";
import { NsCommandError, nsRunner } from "../ns-runner.js";

/** Runs `ns` in the project. A non-zero status is a refusal, with the command's own stderr. */
export const runPlanCommand: PlanRunner["run"] = async (pluginRoot, args, cwd) => {
  try {
    await nsRunner(pluginRoot)(args, { cwd });
    return { ok: true, stderr: "" };
  } catch (error) {
    const stderr = error instanceof NsCommandError ? error.stderr : "";
    return { ok: false, stderr };
  }
};
