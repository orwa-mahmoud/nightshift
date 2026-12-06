import { execFile } from "node:child_process";
import { join } from "node:path";
import { NS_TIMEOUT_MS } from "./config.js";
import { NS_RELATIVE_PATH } from "./plugin-locator.js";

export interface NsResult {
  readonly stdout: string;
  readonly stderr: string;
}

export class NsCommandError extends Error {
  constructor(
    readonly args: readonly string[],
    readonly cwd: string,
    readonly stderr: string,
    cause: unknown,
  ) {
    super(`ns ${args.join(" ")} failed in ${cwd}: ${stderr.trim() || String(cause)}`, { cause });
    this.name = "NsCommandError";
  }
}

/** A child `ns` must not inherit a shift's workspace or run, or it would act on that shift. */
const childEnv = (extra: Readonly<Record<string, string>> | undefined): NodeJS.ProcessEnv => {
  const env: NodeJS.ProcessEnv = { ...process.env, ...extra };
  delete env.NIGHTSHIFT_WORKSPACE;
  delete env.NIGHTSHIFT_RUN;
  return env;
};

/** Runs the installed plugin's `ns` with arguments, never through a shell. */
export const nsRunner = (pluginRoot: string) => {
  const command = join(pluginRoot, ...NS_RELATIVE_PATH);
  return (args: readonly string[], options: { readonly cwd: string; readonly env?: Readonly<Record<string, string>> }) =>
    new Promise<NsResult>((resolve, reject) => {
      execFile(
        command,
        [...args],
        { cwd: options.cwd, env: childEnv(options.env), timeout: NS_TIMEOUT_MS, maxBuffer: 16 * 1024 * 1024 },
        (error, stdout, stderr) => {
          if (error) {
            reject(new NsCommandError(args, options.cwd, stderr, error));
            return;
          }
          resolve({ stdout, stderr });
        },
      );
    });
};
