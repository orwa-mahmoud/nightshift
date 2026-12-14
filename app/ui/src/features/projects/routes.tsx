import { Navigate, type RouteObject } from "react-router";
import { PROJECTS_PATHS } from "./paths";

export const projectsRoutes: RouteObject[] = [
  {
    path: PROJECTS_PATHS.list,
    lazy: async () => ({ Component: (await import("./ProjectsPage")).ProjectsPage }),
  },
  { path: PROJECTS_PATHS.folder, element: <Navigate to={PROJECTS_PATHS.list} replace /> },
];
