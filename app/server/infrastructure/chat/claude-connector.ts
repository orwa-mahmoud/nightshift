import { spawn } from "node:child_process";
import type { Readable, Writable } from "node:stream";
import { createInterface } from "node:readline";
import { CHAT_HOSTS, MCP_SERVER_NAME, PERMISSION_TOOL, PERSON_WAIT_MS } from "../../../contracts/chat.js";
import type { ChatConnector, ChatProcess, LaunchOptions, ProcessCallbacks } from "../../application/chat/ports.js";
import { claudeUserMessage, parseClaudeLine } from "../../domain/chat/claude-stream.js";

/** The CLI the person installed and signed in to; never a copy of our own. */
export const CLAUDE_COMMAND = "claude";
/** How long a stopping agent gets after its input closes before it is told to stop. */
const STOP_GRACE_MS = 3_000;
const STDERR_TAIL = 4_000;

/** The command line for one session: streaming JSON both ways, permissions asked through our tool. */
export const claudeArguments = (options: LaunchOptions): string[] => [
  "-p",
  "--input-format",
  "stream-json",
  "--output-format",
  "stream-json",
  "--verbose",
  "--include-partial-messages",
  "--mcp-config",
  JSON.stringify({
    // The permission tool waits on the person, so its calls may take as long as the person does.
    mcpServers: { [MCP_SERVER_NAME]: { type: "http", url: options.mcp.url, headers: { Authorization: `Bearer ${options.mcp.token}` }, timeout: PERSON_WAIT_MS } },
  }),
  "--permission-prompt-tool",
  `mcp__${MCP_SERVER_NAME}__${PERMISSION_TOOL}`,
  // The app's own tools carry their own approval: the catalog holds every write for the person.
  "--allowedTools",
  `mcp__${MCP_SERVER_NAME}__*`,
  "--append-system-prompt",
  options.instructions,
  ...(options.model === null ? [] : ["--model", options.model]),
  ...(options.resumeHostSessionId === null ? [] : ["--resume", options.resumeHostSessionId]),
];

/** What the connector needs from the agent's process. */
export interface AgentProcess {
  readonly stdin: Writable;
  readonly stdout: Readable;
  readonly stderr: Readable;
  on(event: "exit", listener: (code: number | null) => void): unknown;
  on(event: "error", listener: (error: Error) => void): unknown;
  kill(signal: NodeJS.Signals): boolean;
}

type Spawn = (command: string, args: string[], options: { cwd: string; env: NodeJS.ProcessEnv }) => AgentProcess;

const defaultSpawn: Spawn = (command, args, options) => spawn(command, args, { cwd: options.cwd, env: options.env, stdio: ["pipe", "pipe", "pipe"] });

/** Claude Code over its stream-json mode. */
export const claudeConnector = (spawnProcess: Spawn = defaultSpawn): ChatConnector => ({
  host: CHAT_HOSTS.claude,
  launch(options: LaunchOptions, callbacks: ProcessCallbacks): ChatProcess {
    const child = spawnProcess(CLAUDE_COMMAND, claudeArguments(options), {
      cwd: options.cwd,
      env: { ...process.env, ...options.env, CLAUDE_CODE_MCP_TOOL_IDLE_TIMEOUT: String(PERSON_WAIT_MS) },
    });
    let stderr = "";
    let exited = false;
    child.stderr.setEncoding("utf8");
    child.stderr.on("data", (chunk: string) => {
      stderr = (stderr + chunk).slice(-STDERR_TAIL);
    });
    createInterface({ input: child.stdout }).on("line", (line) => {
      const parsed = parseClaudeLine(line);
      if (parsed.hostSessionId !== undefined) callbacks.onHostSessionId(parsed.hostSessionId);
      for (const event of parsed.events) callbacks.onEvent(event);
    });
    const exit = new Promise<void>((resolve) => {
      child.on("exit", (code) => {
        exited = true;
        callbacks.onExit(code, stderr.trim());
        resolve();
      });
    });
    child.on("error", (error) => {
      exited = true;
      callbacks.onExit(-1, `${CLAUDE_COMMAND} could not start: ${error.message}`);
    });
    return {
      send(text) {
        child.stdin.write(claudeUserMessage(text));
      },
      async stop() {
        if (exited) return;
        child.stdin.end();
        const timer = setTimeout(() => child.kill("SIGINT"), STOP_GRACE_MS);
        await exit;
        clearTimeout(timer);
      },
    };
  },
});
