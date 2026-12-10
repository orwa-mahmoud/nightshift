import { constants } from "node:fs";
import { access, readFile, stat } from "node:fs/promises";
import { join, resolve } from "node:path";
import type { PluginSource, PluginStatus } from "../../contracts/plugin.js";
import { NIGHTSHIFT_PLUGIN, PLUGIN_ID, PLUGIN_SOURCES } from "../../contracts/plugin.js";
import type { PluginLocator } from "../application/ports.js";
import { isAbsent, recordEntries } from "./record-files.js";

/** The plugin's command, relative to its root. */
export const NS_RELATIVE_PATH = ["runtime", "ns"] as const;
const CLAUDE_INSTALLED_PLUGINS = [".claude", "plugins", "installed_plugins.json"] as const;
const CLAUDE_MANIFEST = ".claude-plugin";
const CODEX_MANIFEST = ".codex-plugin";

const readJson = async (path: string): Promise<unknown> => {
  try {
    return JSON.parse(await readFile(path, "utf8")) as unknown;
  } catch (error) {
    if (isAbsent(error)) return undefined;
    throw new Error(`reading the plugin metadata at ${path} failed`, { cause: error });
  }
};

const metadata = async (path: string) => {
  try {
    return await stat(path);
  } catch (error) {
    if (isAbsent(error)) return undefined;
    throw new Error(`reading the plugin path ${path} failed`, { cause: error });
  }
};

const readVersion = async (root: string, source: PluginSource): Promise<string | null> => {
  const manifests = source === PLUGIN_SOURCES.codex ? [CODEX_MANIFEST, CLAUDE_MANIFEST] : [CLAUDE_MANIFEST, CODEX_MANIFEST];
  for (const manifest of manifests) {
    const parsed = await readJson(join(root, manifest, "plugin.json"));
    if (typeof parsed === "object" && parsed !== null && "version" in parsed && typeof parsed.version === "string") return parsed.version;
  }
  return null;
};

const claudeInstallPath = async (home: string): Promise<string | undefined> => {
  const parsed = await readJson(join(home, ...CLAUDE_INSTALLED_PLUGINS));
  const plugins = typeof parsed === "object" && parsed !== null && "plugins" in parsed ? parsed.plugins : undefined;
  if (typeof plugins !== "object" || plugins === null) return undefined;
  const entries = (plugins as Record<string, unknown>)[PLUGIN_ID];
  const first: unknown = Array.isArray(entries) ? entries[0] : undefined;
  return typeof first === "object" && first !== null && "installPath" in first && typeof first.installPath === "string"
    ? first.installPath
    : undefined;
};

type Installed = Extract<PluginStatus, { installed: true }>;

const isRunnable = async (path: string): Promise<boolean> => {
  if (!(await metadata(path))?.isFile()) return false;
  try {
    await access(path, constants.X_OK);
    return true;
  } catch (error) {
    if (isAbsent(error) || (error instanceof Error && "code" in error && error.code === "EACCES")) return false;
    throw new Error(`checking access to the plugin runtime at ${path} failed`, { cause: error });
  }
};

const installedAt = async (root: string | undefined, source: PluginSource): Promise<Installed | undefined> => {
  if (!root || !(await isRunnable(join(root, ...NS_RELATIVE_PATH)))) return undefined;
  return { installed: true, source, root, version: await readVersion(root, source) };
};

/** The newest usable runtime in Codex's cache for the Nightshift marketplace. */
const codexInstall = async (codexHome: string): Promise<Installed | undefined> => {
  const cache = resolve(codexHome, "plugins", "cache", NIGHTSHIFT_PLUGIN.marketplace, NIGHTSHIFT_PLUGIN.name);
  const versions: { root: string; modifiedAt: number; name: string }[] = [];
  for (const entry of await recordEntries(cache)) {
    if (!entry.isDirectory() || entry.name.startsWith(".")) continue;
    const root = join(cache, entry.name);
    const folder = await metadata(root);
    if (folder?.isDirectory()) versions.push({ root, modifiedAt: folder.mtimeMs, name: entry.name });
  }
  versions.sort((left, right) => right.modifiedAt - left.modifiedAt || right.name.localeCompare(left.name, "en", { numeric: true }));
  for (const { root } of versions) {
    const installed = await installedAt(root, PLUGIN_SOURCES.codex);
    if (installed !== undefined) return installed;
  }
  return undefined;
};

/** Use the explicit plugin folder, then a supported host's installed runtime. */
export const pluginLocator = (env: Readonly<Record<string, string | undefined>>, home: string): PluginLocator => ({
  async locate() {
    const codexHome = env.CODEX_HOME;
    const codexFolder = codexHome === undefined || codexHome === "" ? join(home, ".codex") : codexHome;
    return await installedAt(env.NIGHTSHIFT_PLUGIN_ROOT, PLUGIN_SOURCES.environment)
      ?? await installedAt(await claudeInstallPath(home), PLUGIN_SOURCES.claude)
      ?? await codexInstall(codexFolder)
      ?? { installed: false };
  },
});
