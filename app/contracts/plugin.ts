export const NIGHTSHIFT_PLUGIN = { name: "nightshift", marketplace: "nightshift" } as const;
export const PLUGIN_ID = `${NIGHTSHIFT_PLUGIN.name}@${NIGHTSHIFT_PLUGIN.marketplace}`;

/** How the app's runtime was found, when it is not the copy of an agent, which is named by the agent. */
export const PLUGIN_SOURCES = { environment: "environment", packaged: "packaged" } as const;

/** `environment`, `packaged`, or the name of the agent whose copy the app runs. */
export type PluginSource = string;

export type PluginStatus =
  | { readonly installed: true; readonly source: PluginSource; readonly root: string; readonly version: string | null }
  /** `detail` says why a copy that was found cannot run; null when none was found. */
  | { readonly installed: false; readonly detail?: string | null };

/** Where a person without the plugin is sent to install it. */
export const PLUGIN_INSTALL_URL = "https://github.com/orwa-mahmoud/nightshift#install";
