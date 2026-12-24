import { PROJECT_STATES } from "@contracts/projects";
import { fillPath } from "@shared/api/paths";
import { PROJECT_PATH } from "@shared/project-tabs";
import type { ReactNode } from "react";
import { Navigate } from "react-router";
import { projectById, useProjects } from "./use-projects";

/**
 * What is said of a record its project does not have. The core finds no record either while the project is off the list,
 * its folder is away or it waits to be set up, and the project's own page says which of these it is and what helps.
 */
export const InReadyProject = ({ projectId, children }: Readonly<{ projectId: string; children: ReactNode }>) => {
  const projects = useProjects();
  const known = projects.data !== undefined && !projects.isFetching;
  if (known && projectById(projects.data, projectId)?.state !== PROJECT_STATES.ready) return <Navigate to={fillPath(PROJECT_PATH, { projectId })} replace />;
  return children;
};
