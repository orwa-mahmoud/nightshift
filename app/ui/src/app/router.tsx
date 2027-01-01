import { projectsRoutes } from "@features/projects/routes";
import { settingsRoutes } from "@features/settings/routes";
import { shiftsRoutes } from "@features/shifts/routes";
import { plansRoutes } from "@features/plans/routes";
import { decisionsRoutes } from "@features/decisions/routes";
import { findingsRoutes } from "@features/findings/routes";
import { catalogsRoutes } from "@features/catalogs/routes";
import { controlRoomRoutes } from "@features/control-room/routes";
import { healthRoutes } from "@features/health/routes";
import { usageRoutes } from "@features/usage/routes";
import { agentsRoutes } from "@features/agents/routes";
import { charactersRoutes } from "@features/characters/routes";
import { delegationsRoutes } from "@features/delegations/routes";
import { attestationRoutes } from "@features/attestation/routes";
import { memoriesRoutes } from "@features/memories/routes";
import { schedulesRoutes } from "@features/schedules/routes";
import { sessionsRoutes, sessionWindowRoute } from "@features/chat/routes";
import { PROJECTS_PATHS } from "@features/projects/paths";
import { createBrowserRouter, matchRoutes } from "react-router";
import { NotFound } from "./errors/NotFound";
import { RouteError } from "./errors/RouteError";
import { Frame } from "./frame/Frame";
import { ProjectAddress } from "./project/ProjectAddress";
import { isAppPath } from "@shared/delegation/guidance";
import { PageSkeleton } from "@shared/ui/CardsSkeleton";

/** The route every address without a page falls to. */
const NO_PAGE = "*";

/** Every feature's routes, inside the frame. A feature adds its routes file and one line here. */
export const router = createBrowserRouter([
  {
    element: <Frame />,
    errorElement: <RouteError />,
    children: [
      {
        element: <ProjectAddress />,
        // While a page's code first loads, the frame is there already, with the shape of a page in it.
        hydrateFallbackElement: <PageSkeleton />,
        children: [
          ...projectsRoutes,
          { path: PROJECTS_PATHS.project, lazy: async () => ({ Component: (await import("./project/ProjectPage")).ProjectPage }) },
          ...shiftsRoutes,
          ...plansRoutes,
          ...decisionsRoutes,
          ...findingsRoutes,
          ...catalogsRoutes,
          ...usageRoutes,
          ...healthRoutes,
          ...controlRoomRoutes,
          ...agentsRoutes,
          ...charactersRoutes,
          ...delegationsRoutes,
          ...attestationRoutes,
          ...memoriesRoutes,
          ...schedulesRoutes,
          ...sessionsRoutes,
          ...settingsRoutes,
          // An address no page answers is not a failure: it says so, and the dock stays.
          { path: NO_PAGE, element: <NotFound /> },
        ],
      },
    ],
  },
  { ...sessionWindowRoute, errorElement: <RouteError /> },
]);

/** Whether an address leads to one of the app's own pages. */
export const isAppPage = (path: string): boolean => {
  const page = isAppPath(path) ? matchRoutes(router.routes, path)?.at(-1) : undefined;
  return page !== undefined && page.route.path !== NO_PAGE;
};
