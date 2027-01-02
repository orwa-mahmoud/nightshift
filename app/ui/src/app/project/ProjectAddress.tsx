import { PROJECT_STATES } from "@contracts/projects";
import { fillPath } from "@shared/api/paths";
import { PROJECT_PATH } from "@shared/project-tabs";
import { projectById, useProjects } from "@shared/projects/use-projects";
import { Navigate, Outlet, useLocation, useMatch } from "react-router";
import { ProjectGone } from "./ProjectGone";

/**
 * The page an address leads to. One that names a project by the id of another of its folders goes to the same page under the project's own id, and
 * while the project's folder is not there, each of its pages says so in its place and is back once the folder is.
 */
export const ProjectAddress = () => {
  const { pathname, search, hash } = useLocation();
  const named = useMatch(`${PROJECT_PATH}/*`)?.params.projectId;
  const projects = useProjects();
  const project = named === undefined ? undefined : projectById(projects.data, named);
  const own = project?.id;
  if (project?.state === PROJECT_STATES.missing && own === named) return <ProjectGone project={project} />;
  if (named === undefined || own === undefined || own === named) return <Outlet />;
  const pathOf = (projectId: string) => fillPath(PROJECT_PATH, { projectId });
  return <Navigate to={{ pathname: pathname.replace(pathOf(named), pathOf(own)), search, hash }} replace />;
};
