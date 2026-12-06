import { projectsRoutes } from "@features/projects/routes";
import { settingsRoutes } from "@features/settings/routes";
import { createBrowserRouter } from "react-router";
import { RouteError } from "./errors/RouteError";
import { Frame } from "./frame/Frame";

/** Every feature's routes, inside the frame. A feature adds its routes file and one line here. */
export const router = createBrowserRouter([
  {
    element: <Frame />,
    errorElement: <RouteError />,
    children: [...projectsRoutes, ...settingsRoutes],
  },
]);
