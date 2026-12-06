import { spawn } from "node:child_process";
import type { Readable, Writable } from "node:stream";

/** How long a stopping agent gets after its input closes before it is told to stop. */
export const STOP_GRACE_MS = 3_000;
/** How much of an agent's stderr is kept to say why it stopped. */
export const STDERR_TAIL = 4_000;

/** What a connector needs from the agent's process. */
export interface AgentProcess {
  readonly stdin: Writable;
  readonly stdout: Readable;
  readonly stderr: Readable;
  on(event: "exit", listener: (code: number | null) => void): unknown;
  on(event: "error", listener: (error: Error) => void): unknown;
  kill(signal: NodeJS.Signals): boolean;
}

/** Starts an agent's process; tests pass a stand-in that plays a recorded session. */
export type Spawn = (command: string, args: readonly string[], options: { cwd: string; env: NodeJS.ProcessEnv }) => AgentProcess;

export const defaultSpawn: Spawn = (command, args, options) => spawn(command, args, { cwd: options.cwd, env: options.env, stdio: ["pipe", "pipe", "pipe"] });
