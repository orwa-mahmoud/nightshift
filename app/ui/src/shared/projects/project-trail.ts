import { PROJECTS_LIST_PATH, projectTabPath, type ProjectTab } from "@shared/project-tabs";
import type { PageCrumb } from "@shared/ui/PageActions";
import { useTranslation } from "react-i18next";
import { useProjectNames } from "../project-names";
import { projectById, useProjects } from "./use-projects";

/** The way back up from a page inside a project: the projects list, then the project, once its name is known. */
export const useProjectTrail = (projectId: string, tab: ProjectTab = "shifts"): readonly PageCrumb[] => {
  const { t } = useTranslation();
  const projects = useProjects();
  const project = projectById(projects.data, projectId);
  const names = useProjectNames();
  const list: PageCrumb = { label: t("nav.projects"), to: PROJECTS_LIST_PATH };
  return project === undefined ? [list] : [list, { label: names.get(project.id) ?? project.name, to: projectTabPath(projectId, tab) }];
};
