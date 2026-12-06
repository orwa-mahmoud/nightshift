import { projectsRoutes } from "@features/projects/routes";
import { createBrowserRouter } from "react-router";

/** Every feature's routes, joined in one place. A feature adds its routes file and one line here. */
export const router = createBrowserRouter([...projectsRoutes]);
