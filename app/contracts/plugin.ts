export const NIGHTSHIFT_PLUGIN = { name: "nightshift", marketplace: "nightshift" } as const;
export const PLUGIN_ID = `${NIGHTSHIFT_PLUGIN.name}@${NIGHTSHIFT_PLUGIN.marketplace}`;

export const PLUGIN_SOURCES = {
  environment: "environment",
  claude: "claude",
  codex: "codex",
} as const;

export type PluginSource = (typeof PLUGIN_SOURCES)[keyof typeof PLUGIN_SOURCES];

export type PluginStatus =
  | { readonly installed: true; readonly source: PluginSource; readonly root: string; readonly version: string | null }
  | { readonly installed: false };

/** Where a person without the plugin is sent to install it. */
export const PLUGIN_INSTALL_URL = "https://github.com/orwa-mahmoud/nightshift#install";
