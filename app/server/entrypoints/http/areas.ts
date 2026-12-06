import type { HttpArea } from "./area.js";
import { historyArea } from "./history/routes.js";
import { plansArea } from "./plans/routes.js";
import { projectsArea } from "./projects/routes.js";
import { runsArea } from "./runs/routes.js";
import { settingsArea } from "./settings/routes.js";
import { chatArea } from "./chat/routes.js";
import { agentsArea } from "./agents/routes.js";
import { schedulesArea } from "./schedules/routes.js";

/** Every record area the server offers. An area adds its folder and one line here. */
export const HTTP_AREAS: readonly HttpArea[] = [projectsArea, runsArea, plansArea, settingsArea, chatArea, historyArea, agentsArea, schedulesArea];
