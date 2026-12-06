import type { Logger, PluginLocator } from "../application/ports.js";
import type { ShiftControl } from "../application/runs/runs-service.js";
import type { StartRequest } from "../domain/runs/actions.js";
import { RUN_ERROR_CODES } from "../../contracts/runs.js";
import { nsChildEnv, nsExit } from "./ns-runner.js";

const STDERR_LIMIT = 2_000;

/** The run name `start-run` prints once the folder exists: `ok run <name>`. */
export const startedRunId = (stdout: string): string | undefined => {
  for (const line of stdout.split("\n")) {
    if (!line.startsWith("ok run ")) continue;
    const id = line.slice("ok run ".length).trim();
    if (id !== "") return id;
  }
  return undefined;
};

const pluginRoot = async (plugin: PluginLocator): Promise<string | undefined> => {
  const status = await plugin.locate();
  return status.installed ? status.root : undefined;
};

const startArgs = (projectPath: string, request: StartRequest): string[] => {
  const args = ["start-run", "--project", projectPath, "--plan", request.plan, "--host", request.host];
  if (request.background) args.push("--background");
  if (request.model !== null) args.push("--model", request.model);
  if (request.effort !== null) args.push("--effort", request.effort);
  if (request.settings !== null) args.push("--settings", request.settings);
  if (request.branch !== null) args.push("--branch", request.branch);
  return args;
};

/**
 * Runs `start-run`, `stop-shift` and `send-message`. A stop that exits 2 still wrote the stop-work
 * order; the plugin uses 2 when it could not confirm the watchman, and the files are the result.
 */
export const nsShiftControl = (
  plugin: PluginLocator,
  logger: Logger,
  /** The started agent's own environment, such as the API key the person saved for it. */
  environmentFor: (host: string) => Readonly<Record<string, string>> = () => ({}),
): ShiftControl => {
  const run = async (
    projectPath: string,
    args: readonly string[],
    accept: (code: number) => boolean,
    extraEnv: Readonly<Record<string, string>> = {},
  ) => {
    const root = await pluginRoot(plugin);
    if (root === undefined) return { ok: false as const, code: RUN_ERROR_CODES.pluginMissing };
    const exit = await nsExit(root)(args, { cwd: projectPath, env: { ...nsChildEnv(), ...extraEnv } });
    if (!accept(exit.code)) {
      logger.error({ verb: args[0], code: exit.code, stderr: exit.stderr.slice(0, STDERR_LIMIT) }, "ns refused a run action");
      return { ok: false as const, code: RUN_ERROR_CODES.actionFailed };
    }
    return { ok: true as const, stdout: exit.stdout };
  };

  return {
    async start(projectPath, request) {
      const result = await run(projectPath, startArgs(projectPath, request), (code) => code === 0, environmentFor(request.host));
      if (!result.ok) return result;
      const runId = startedRunId(result.stdout);
      if (runId === undefined) return { ok: false, code: RUN_ERROR_CODES.actionFailed };
      return { ok: true, runId };
    },

    async stop(projectPath, runName, reason) {
      const args = ["stop-shift", "--project", projectPath, "--run", runName];
      if (reason !== null) args.push("--reason", reason);
      const result = await run(projectPath, args, (code) => code === 0 || code === 2);
      if (!result.ok) return result;
      return { ok: true, runId: runName };
    },

    async message(projectPath, runName, text) {
      const result = await run(projectPath, ["send-message", "--project", projectPath, "--run", runName, "--text", text], (code) => code === 0);
      if (!result.ok) return result;
      return { ok: true, runId: runName };
    },
  };
};
