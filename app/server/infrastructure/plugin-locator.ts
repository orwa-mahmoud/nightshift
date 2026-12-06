import { access, readFile } from "node:fs/promises";
import { join } from "node:path";
import type { PluginSource, PluginStatus } from "../../contracts/plugin.js";
import { PLUGIN_SOURCES } from "../../contracts/plugin.js";
import type { PluginLocator } from "../application/ports.js";

/** The plugin's command, relative to its root. */
export const NS_RELATIVE_PATH = ["runtime", "ns"] as const;
const CLAUDE_INSTALLED_PLUGINS = [".claude", "plugins", "installed_plugins.json"] as const;
const CLAUDE_PLUGIN_KEY = "nightshift@nightshift";

const exists = async (path: string): Promise<boolean> => {
  try {
    await access(path);
    return true;
  } catch {
    return false;
  }
};

const readVersion = async (root: string): Promise<string | null> => {
  const manifest = join(root, ".claude-plugin", "plugin.json");
  if (!(await exists(manifest))) return null;
  const parsed: unknown = JSON.parse(await readFile(manifest, "utf8"));
  return typeof parsed === "object" && parsed !== null && "version" in parsed && typeof parsed.version === "string"
    ? parsed.version
    : null;
};

interface InstalledPlugin {
  readonly installPath?: unknown;
}

const claudeInstallPath = async (home: string): Promise<string | undefined> => {
  const file = join(home, ...CLAUDE_INSTALLED_PLUGINS);
  if (!(await exists(file))) return undefined;
  let parsed: unknown;
  try {
    parsed = JSON.parse(await readFile(file, "utf8"));
  } catch (error) {
    throw new Error(`reading Claude Code's plugin list at ${file} failed`, { cause: error });
  }
  const plugins = typeof parsed === "object" && parsed !== null && "plugins" in parsed ? parsed.plugins : undefined;
  if (typeof plugins !== "object" || plugins === null) return undefined;
  const entries: unknown = (plugins as Record<string, unknown>)[CLAUDE_PLUGIN_KEY];
  if (!Array.isArray(entries)) return undefined;
  const first = entries[0] as InstalledPlugin | undefined;
  return typeof first?.installPath === "string" ? first.installPath : undefined;
};

/**
 * Finds the installed plugin: the folder `NIGHTSHIFT_PLUGIN_ROOT` names, else the copy Claude Code
 * installed. A root counts only when its `runtime/ns` is there.
 */
export const pluginLocator = (env: Readonly<Record<string, string | undefined>>, home: string): PluginLocator => ({
  async locate(): Promise<PluginStatus> {
    const candidates: { readonly root: string | undefined; readonly source: PluginSource }[] = [
      { root: env["NIGHTSHIFT_PLUGIN_ROOT"], source: PLUGIN_SOURCES.environment },
      { root: await claudeInstallPath(home), source: PLUGIN_SOURCES.claude },
    ];
    for (const { root, source } of candidates) {
      if (root === undefined || root === "") continue;
      if (!(await exists(join(root, ...NS_RELATIVE_PATH)))) continue;
      return { installed: true, source, root, version: await readVersion(root) };
    }
    return { installed: false };
  },
});
