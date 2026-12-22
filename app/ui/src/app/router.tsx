import { projectsRoutes } from "@features/projects/routes";
import { settingsRoutes } from "@features/settings/routes";
import { shiftsRoutes } from "@features/shifts/routes";
import { plansRoutes } from "@features/plans/routes";
import { decisionsRoutes } from "@features/decisions/routes";
import { catalogsRoutes } from "@features/catalogs/routes";
import { healthRoutes } from "@features/health/routes";
import { historyRoutes } from "@features/history/routes";
import { agentsRoutes } from "@features/agents/routes";
import { charactersRoutes } from "@features/characters/routes";
import { delegationsRoutes } from "@features/delegations/routes";
import { attestationRoutes } from "@features/attestation/routes";
import { schedulesRoutes } from "@features/schedules/routes";
import { sessionsRoutes, sessionWindowRoute } from "@features/chat/routes";
import { PROJECTS_PATHS } from "@features/projects/paths";
import { createBrowserRouter } from "react-router";
import { NotFound } from "./errors/NotFound";
import { RouteError } from "./errors/RouteError";
import { Frame } from "./frame/Frame";
import { ProjectAddress } from "./project/ProjectAddress";
import { PageSkeleton } from "@shared/ui/CardsSkeleton";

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
          ...catalogsRoutes,
          ...historyRoutes,
          ...healthRoutes,
          ...agentsRoutes,
          ...charactersRoutes,
          ...delegationsRoutes,
          ...attestationRoutes,
          ...schedulesRoutes,
          ...sessionsRoutes,
          ...settingsRoutes,
          // An address no page answers is not a failure: it says so, and the dock stays.
          { path: "*", element: <NotFound /> },
        ],
      },
    ],
  },
  { ...sessionWindowRoute, errorElement: <RouteError /> },
]);
