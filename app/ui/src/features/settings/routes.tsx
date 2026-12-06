import type { RouteObject } from "react-router";
import { SETTINGS_PAGE_PATHS } from "./paths";

export const settingsRoutes: RouteObject[] = [
  {
    path: SETTINGS_PAGE_PATHS.root,
    lazy: async () => ({ Component: (await import("./SettingsPage")).SettingsPage }),
  },
];
