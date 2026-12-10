import { PROJECTS_LIST_PATH, projectTabPath, type ProjectTab } from "@shared/project-tabs";
import type { PageCrumb } from "@shared/ui/PageActions";
import { useTranslation } from "react-i18next";
import { useProjects } from "./use-projects";

/** The way back up from a page inside a project: the projects list, then the project, once its name is known. */
export const useProjectTrail = (projectId: string, tab: ProjectTab = "runs"): readonly PageCrumb[] => {
  const { t } = useTranslation();
  const projects = useProjects();
  const project = projects.data?.projects.find((candidate) => candidate.id === projectId);
  const list: PageCrumb = { label: t("nav.projects"), to: PROJECTS_LIST_PATH };
  return project === undefined ? [list] : [list, { label: project.name, to: projectTabPath(projectId, tab) }];
};
