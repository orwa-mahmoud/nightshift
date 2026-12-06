import type { HttpArea } from "./area.js";
import { plansArea } from "./plans/routes.js";
import { projectsArea } from "./projects/routes.js";
import { settingsArea } from "./settings/routes.js";

/** Every record area the server offers. An area adds its folder and one line here. */
export const HTTP_AREAS: readonly HttpArea[] = [projectsArea, settingsArea, plansArea];
