import { PROJECT_STATES } from "@contracts/projects";
import { NAMESPACES } from "@core/constants";
import { projectById, useIsOffList, useProjects } from "@shared/projects/use-projects";
import { useTranslation } from "react-i18next";

interface ChatProject {
  /** Why nothing of the conversation's project can be reached; null while it can. */
  readonly note: string | null;
  /** The project whose records a message can take; null while there is none to read them from. */
  readonly recordProject: string | null;
}

/** The project a conversation is in, `own`, or the one it starts in, `startsIn`, and whether it can be reached. */
export const useChatProject = (own: string | null, startsIn: string | undefined): ChatProject => {
  const { t } = useTranslation(NAMESPACES.chat);
  const { t: tProjects } = useTranslation(NAMESPACES.projects);
  const projects = useProjects();
  const isOffList = useIsOffList(own);
  const projectId = own ?? startsIn ?? null;
  const project = projectId === null ? undefined : projectById(projects.data, projectId);
  if (isOffList) return { note: t("offList"), recordProject: null };
  if (project?.state === PROJECT_STATES.missing) return { note: tProjects("gone", { path: project.path }), recordProject: null };
  return { note: null, recordProject: projectId };
};
