import { execFile } from "node:child_process";
import { join } from "node:path";
import { NS_TIMEOUT_MS } from "./config.js";
import { NS_RELATIVE_PATH } from "./plugin-locator.js";

export interface NsResult {
  readonly stdout: string;
  readonly stderr: string;
}

export interface NsExit extends NsResult {
  readonly code: number;
}

/** Session bindings that would steer `ns` at the wrong project. A call names its project itself. */
const SCRUBBED_ENV = ["NIGHTSHIFT_WORKSPACE", "NIGHTSHIFT_RUN", "CLAUDE_PROJECT_DIR", "CODEX_PROJECT_DIR", "CURSOR_PROJECT_DIR"] as const;

/** The environment a child `ns` inherits: this process, without a session's project or run binding. */
export const nsChildEnv = (): Record<string, string> => {
  const env: Record<string, string> = {};
  const scrubbed = new Set<string>(SCRUBBED_ENV);
  for (const [key, value] of Object.entries(process.env)) {
    if (value === undefined || scrubbed.has(key)) continue;
    env[key] = value;
  }
  return env;
};

const exitCode = (error: Error | null): number => {
  if (error === null) return 0;
  const code = "code" in error ? error.code : 1;
  return typeof code === "number" ? code : 1;
};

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

/** Runs the installed plugin's `ns` with arguments, never through a shell. */
export const nsRunner = (pluginRoot: string) => {
  const command = join(pluginRoot, ...NS_RELATIVE_PATH);
  return (args: readonly string[], options: { readonly cwd: string; readonly env?: Readonly<Record<string, string>> }) =>
    new Promise<NsResult>((resolve, reject) => {
      execFile(
        command,
        [...args],
        { cwd: options.cwd, env: { ...process.env, ...options.env }, timeout: NS_TIMEOUT_MS, maxBuffer: 16 * 1024 * 1024 },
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

/**
 * Like `nsRunner`, but a non-zero exit is a result rather than a throw. Stop can exit 2 after the
 * stop-work order is already on disk; the caller decides which codes still count.
 */
export const nsExit = (pluginRoot: string) => {
  const command = join(pluginRoot, ...NS_RELATIVE_PATH);
  return (args: readonly string[], options: { readonly cwd: string; readonly env: Readonly<Record<string, string>> }) =>
    new Promise<NsExit>((resolve) => {
      execFile(
        command,
        [...args],
        { cwd: options.cwd, env: options.env, timeout: NS_TIMEOUT_MS, maxBuffer: 16 * 1024 * 1024 },
        (error, stdout, stderr) => {
          resolve({ stdout, stderr, code: exitCode(error) });
        },
      );
    });
};
