import { homedir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

/** Where the server listens. Only this computer can reach it. */
export const LISTEN_HOST = "127.0.0.1";
/** The first port tried, and how many after it before falling back to one the system picks. */
export const DEFAULT_PORT = 4848;
export const PORT_ATTEMPTS = 20;
/** Records are written in bursts; changes inside this window reach the screen as one event. */
export const CHANGE_BATCH_MS = 150;
/**
 * The folders under `.nightshift/` where records live, relative to it; `*` is each subfolder. The
 * watcher watches these and nothing else: worktrees and saved evidence can hold whole code trees.
 */
export const RECORD_FOLDERS = [
  "",
  "runs",
  "runs/*",
  "runs/*/inbox",
  "runs/*/inbox/decisions",
  "runs/*/receipts",
  "runs/*/run",
  "staging",
  "staging/plans",
  "inbox",
  "inbox/decisions",
  "archive",
  "schedules",
  "schedules/runs/*",
] as const;
/** How long a chat agent may sit idle before its process ends; resuming its conversation costs one start. */
export const CHAT_IDLE_STOP_MS = 10 * 60 * 1000;
/** How long one `ns` command may run before it is stopped. */
export const NS_TIMEOUT_MS = 60_000;

export const NIGHTSHIFT_FOLDER = ".nightshift";
export const PROJECT_LIST_FILE = "projects.md";
/** The app's own folder inside the person's Nightshift folder. */
export const APP_FOLDER = "app";

export interface AppConfig {
  readonly port: number;
  readonly openBrowser: boolean;
  readonly projectListPath: string;
  readonly appFolder: string;
  /** The person's own Nightshift folder: the project list, person-wide schedules, the app folder. */
  readonly userFolder: string;
  readonly uiRoot: string;
  readonly home: string;
}

type Env = Readonly<Record<string, string | undefined>>;

/**
 * The person's own Nightshift folder: `%APPDATA%\nightshift` on Windows, otherwise
 * `$XDG_CONFIG_HOME/nightshift`, else `~/.config/nightshift`. The plugin keeps its per-user files there.
 */
export const userNightshiftFolder = (env: Env, platform: NodeJS.Platform, home: string): string => {
  if (platform === "win32") {
    const appData = env["APPDATA"];
    if (appData === undefined || appData === "") throw new Error("APPDATA is not set, so the Nightshift user folder cannot be found");
    return join(appData, "nightshift");
  }
  const xdg = env["XDG_CONFIG_HOME"];
  return join(xdg !== undefined && xdg !== "" ? xdg : join(home, ".config"), "nightshift");
};

/** The variables that place the person's Nightshift folder; `ns` gets the app's, so both read and write the same files. */
const USER_FOLDER_VARIABLES = ["HOME", "USERPROFILE", "XDG_CONFIG_HOME", "APPDATA"] as const;

export const userFolderEnvOf = (env: Env): Record<string, string> =>
  Object.fromEntries(USER_FOLDER_VARIABLES.flatMap((name) => {
    const value = env[name];
    return value === undefined || value === "" ? [] : [[name, value]];
  }));

/** The built UI ships beside the compiled server, in `dist/ui`. */
const defaultUiRoot = (): string => fileURLToPath(new URL("../../ui", import.meta.url));

export const loadConfig = (
  options: { readonly port?: number; readonly openBrowser?: boolean },
  env: Env = process.env,
  platform: NodeJS.Platform = process.platform,
): AppConfig => {
  const home = env["HOME"] ?? env["USERPROFILE"] ?? homedir();
  const userFolder = userNightshiftFolder(env, platform, home);
  return {
    port: options.port ?? DEFAULT_PORT,
    openBrowser: options.openBrowser ?? true,
    projectListPath: join(userFolder, PROJECT_LIST_FILE),
    appFolder: join(userFolder, APP_FOLDER),
    userFolder,
    uiRoot: env["NIGHTSHIFT_APP_UI_ROOT"] ?? defaultUiRoot(),
    home,
  };
};
