import type { ProjectSummary } from "@contracts/projects";
import { useProjectNames } from "@shared/project-names";
import type { UseQueryResult } from "@tanstack/react-query";
import { projectById, readyProjects, useProjects } from "./use-projects";

/** The projects a list is of: the one named, or every ready one. */
export const useProjectsOf = (projectId: string | undefined) => {
  const list = useProjects();
  const projects: readonly ProjectSummary[] = projectId === undefined ? readyProjects(list.data) : [projectById(list.data, projectId)].filter((project) => project !== undefined);
  return { list, projects };
};

/** How a list made of one answer per project stands, `results` being each project's own in the order of `projects`. */
export const useStandingOf = ({ list, projects }: ReturnType<typeof useProjectsOf>, results: readonly UseQueryResult[]) => {
  const names = useProjectNames();
  const failed = results.filter((result) => result.isError);
  const none = failed.length === results.length;
  return {
    /** Every project's answer is here as it stands now. */
    isRead: list.isSuccess && !list.isFetching && results.every((result) => result.isSuccess && !result.isFetching),
    isPending: list.isPending || results.some((result) => result.isPending),
    error: list.error ?? (none ? failed[0]?.error : null) ?? null,
    /** The projects that could not be read while others could, by name. */
    unread: none ? [] : projects.filter((_, index) => results[index]?.isError === true).map((project) => names.get(project.id) ?? project.name),
    hasData: list.data !== undefined && (results.length === 0 || results.some((result) => result.data !== undefined)),
    refetch: () => {
      if (list.error !== null) void list.refetch();
      for (const result of results) {
        if (result.error !== null) void result.refetch();
      }
    },
  };
};
