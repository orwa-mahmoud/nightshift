import { execFile } from "node:child_process";
import { readFile } from "node:fs/promises";
import { join } from "node:path";
import type { ChatHost } from "../../../contracts/chat.js";
import { NIGHTSHIFT_PLUGIN, PLUGIN_ID } from "../../../contracts/plugin.js";
import type { PluginReport } from "../../application/agents/agents-service.js";

/** The marketplace and plugin names every agent installs Nightshift by. */
export const MARKETPLACE_SOURCE = "orwa-mahmoud/nightshift";
const COMMAND_TIMEOUT_MS = 120_000;

interface PluginCommands {
  readonly cli: string;
  readonly install: readonly (readonly string[])[];
  readonly update: readonly (readonly string[])[];
}

/** Each agent's own commands for installing and updating the plugin; absent where only its app can. */
export const PLUGIN_COMMANDS: Readonly<Partial<Record<ChatHost, PluginCommands>>> = {
  claude: {
    cli: "claude",
    install: [
      ["plugin", "marketplace", "add", MARKETPLACE_SOURCE],
      ["plugin", "install", PLUGIN_ID],
    ],
    update: [["plugin", "update", PLUGIN_ID]],
  },
  codex: {
    cli: "codex",
    install: [
      ["plugin", "marketplace", "add", MARKETPLACE_SOURCE],
      ["plugin", "add", PLUGIN_ID],
    ],
    update: [
      ["plugin", "marketplace", "upgrade"],
      ["plugin", "add", PLUGIN_ID],
    ],
  },
};

export type CommandRunner = (command: string, args: readonly string[]) => Promise<string>;

export const runCommand: CommandRunner = (command, args) =>
  new Promise<string>((resolve, reject) => {
    execFile(command, [...args], { timeout: COMMAND_TIMEOUT_MS, maxBuffer: 8 * 1024 * 1024 }, (error, stdout, stderr) => {
      if (error) {
        reject(new Error(`${command} ${args.join(" ")} failed: ${stderr.trim() || error.message}`, { cause: error }));
        return;
      }
      resolve(stdout);
    });
  });

const isMissingCommand = (error: unknown): boolean => {
  const cause = error instanceof Error ? (error.cause ?? error) : error;
  return cause instanceof Error && "code" in cause && cause.code === "ENOENT";
};

const NOT_INSTALLED: PluginReport = { installed: false, version: null };

/** Claude Code records each install in its plugin list file. */
const claudePlugin = async (home: string): Promise<PluginReport> => {
  try {
    const parsed = JSON.parse(await readFile(join(home, ".claude", "plugins", "installed_plugins.json"), "utf8")) as {
      plugins?: Record<string, { version?: unknown }[]>;
    };
    const entry = parsed.plugins?.[PLUGIN_ID]?.[0];
    return entry === undefined ? NOT_INSTALLED : { installed: true, version: typeof entry.version === "string" ? entry.version : null };
  } catch (error) {
    if (error instanceof Error && "code" in error && error.code === "ENOENT") return NOT_INSTALLED;
    throw new Error("reading Claude Code's plugin list failed", { cause: error });
  }
};

/** Codex prints a table: plugin, status, version, source. */
export const codexPluginFromList = (text: string): PluginReport => {
  const line = text.split("\n").find((candidate) => candidate.trim().startsWith(`${NIGHTSHIFT_PLUGIN.name}@`));
  if (line === undefined || !/\binstalled\b/.test(line)) return NOT_INSTALLED;
  return { installed: true, version: /\s(\d+\.\d+\.\d+)\s/.exec(line)?.[1] ?? null };
};

/** The list itself, or the `plugins` list an object wraps it in. */
const pluginEntries = (parsed: unknown): unknown[] => {
  if (Array.isArray(parsed)) return parsed;
  return typeof parsed === "object" && parsed !== null && "plugins" in parsed && Array.isArray(parsed.plugins) ? parsed.plugins : [];
};

/** Antigravity lists its plugins as JSON. */
export const antigravityPluginFromList = (text: string): PluginReport => {
  const parsed: unknown = JSON.parse(text);
  const list = pluginEntries(parsed);
  const entry = list.find((item): item is { name: string; version?: unknown } => typeof item === "object" && item !== null && "name" in item && item.name === NIGHTSHIFT_PLUGIN.name);
  return entry === undefined ? NOT_INSTALLED : { installed: true, version: typeof entry.version === "string" ? entry.version : null };
};

/** Reads each agent's plugin its own way, and installs or updates it with that agent's own commands. */
export const pluginProbe = (home: string, run: CommandRunner = runCommand) => ({
  async pluginOf(host: ChatHost): Promise<PluginReport> {
    try {
      if (host === "claude") return await claudePlugin(home);
      if (host === "codex") return codexPluginFromList(await run("codex", ["plugin", "list"]));
      if (host === "antigravity") return antigravityPluginFromList(await run("agy", ["plugin", "list", "--json"]));
      // Cursor installs plugins from its own app and offers no command that lists them.
      return NOT_INSTALLED;
    } catch (error) {
      if (isMissingCommand(error)) return NOT_INSTALLED;
      throw error;
    }
  },
  canInstall(host: ChatHost): boolean {
    return PLUGIN_COMMANDS[host] !== undefined;
  },
  async install(host: ChatHost, update: boolean): Promise<void> {
    const commands = PLUGIN_COMMANDS[host];
    if (commands === undefined) throw new Error(`there is no command to install the plugin into ${host}`);
    for (const args of update ? commands.update : commands.install) await run(commands.cli, args);
  },
});
