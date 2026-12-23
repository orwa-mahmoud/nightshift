import type { HealthWords } from "./health.js";

export const NIGHTSHIFT_PLUGIN = { name: "nightshift", marketplace: "nightshift" } as const;

/** How the app's runtime was found, when it is not the copy of an agent, which is named by the agent. */
export const PLUGIN_SOURCES = { environment: "environment", packaged: "packaged" } as const;

export type PluginStatus =
  /** `source` is `environment`, `packaged`, or the name of the agent whose copy the app runs. */
  | { readonly installed: true; readonly source: string; readonly root: string; readonly version: string | null }
  /** `detail` says why a copy that was found cannot run, and `words` is what a page words that from; null when none was found. */
  | { readonly installed: false; readonly detail?: string | null; readonly words?: HealthWords | null };

/** Where a person without the plugin is sent to install it. */
export const PLUGIN_INSTALL_URL = "https://github.com/orwa-mahmoud/nightshift#install";
