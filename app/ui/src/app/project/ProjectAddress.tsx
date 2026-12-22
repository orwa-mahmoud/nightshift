import { fillPath } from "@shared/api/paths";
import { PROJECT_PATH } from "@shared/project-tabs";
import { projectById, useProjects } from "@shared/projects/use-projects";
import { Navigate, Outlet, useLocation, useMatch } from "react-router";

/** The page an address leads to. One that names a project by the id of another of its folders goes to the same page under the project's own id. */
export const ProjectAddress = () => {
  const { pathname, search, hash } = useLocation();
  const named = useMatch(`${PROJECT_PATH}/*`)?.params.projectId;
  const projects = useProjects();
  const own = named === undefined ? undefined : projectById(projects.data, named)?.id;
  if (named === undefined || own === undefined || own === named) return <Outlet />;
  const pathOf = (projectId: string) => fillPath(PROJECT_PATH, { projectId });
  return <Navigate to={{ pathname: pathname.replace(pathOf(named), pathOf(own)), search, hash }} replace />;
};
