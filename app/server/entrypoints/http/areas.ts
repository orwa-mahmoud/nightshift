import type { HttpArea } from "./area.js";
import { projectsArea } from "./projects/routes.js";
import { runsArea } from "./runs/routes.js";
import { settingsArea } from "./settings/routes.js";

/** Every record area the server offers. An area adds its folder and one line here. */
export const HTTP_AREAS: readonly HttpArea[] = [projectsArea, runsArea, settingsArea];
