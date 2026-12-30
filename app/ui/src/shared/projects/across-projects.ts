import type { ProjectSummary } from "@contracts/projects";
import { RECORDS_FRESH_MS } from "@core/constants";
import { useProjectNames } from "@shared/project-names";
import { type QueryKey, useQueries, type UseQueryOptions, type UseQueryResult } from "@tanstack/react-query";
import { useCallback, useMemo } from "react";
import { projectById, readyProjects, useProjects } from "./use-projects";

/** The projects a list is of: the one named, or every ready one. */
const useProjectsOf = (projectId: string | undefined): readonly ProjectSummary[] => {
  const { data } = useProjects();
  return useMemo(() => (projectId === undefined ? readyProjects(data) : [projectById(data, projectId)].filter((project) => project !== undefined)), [data, projectId]);
};

/** Reads again each answer that failed. */
const readFailedAgain = (results: readonly UseQueryResult[]) => (): void => {
  for (const result of results) {
    if (result.error !== null) void result.refetch();
  }
};

/**
 * A list made of one answer per project: the one named or, with none, every ready one. `queryOf` says what
 * is asked of a project and `rowsOf` what its answer adds to the list; both are the same function at every
 * draw, so an answer that comes in leaves the rows of every other project the very same objects.
 */
export const useRowsAcross = <TData, TRow, TKey extends QueryKey>(
  projectId: string | undefined,
  queryOf: (projectId: string) => UseQueryOptions<TData, Error, TData, TKey>,
  rowsOf: (answer: TData, project: ProjectSummary, projectName: string) => readonly TRow[],
) => {
  const list = useProjects();
  const projects = useProjectsOf(projectId);
  const names = useProjectNames();
  /** The rows each project's last answer gave, by the project. */
  const given = useMemo(() => new Map<string, { readonly answer: TData; readonly rows: readonly TRow[] }>(), [rowsOf, projects, names]);
  const nameOf = useCallback((project: ProjectSummary) => names.get(project.id) ?? project.name, [names]);
  const combine = useCallback(
    (results: UseQueryResult<TData>[]) => {
      const rowsIn = (project: ProjectSummary, answer: TData): readonly TRow[] => {
        const before = given.get(project.id);
        if (before?.answer === answer) return before.rows;
        const rows = rowsOf(answer, project, nameOf(project));
        given.set(project.id, { answer, rows });
        return rows;
      };
      const none = results.every((result) => result.isError);
      return {
        rows: projects.flatMap((project, index) => {
          const answer = results[index]?.data;
          return answer === undefined ? [] : rowsIn(project, answer);
        }),
        isRead: results.every((result) => result.isSuccess && !result.isFetching),
        isPending: results.some((result) => result.isPending),
        error: none ? (results[0]?.error ?? null) : null,
        /** The projects that could not be read while others could, by name. */
        unread: none ? [] : projects.filter((_, index) => results[index]?.isError === true).map(nameOf),
        hasData: results.length === 0 || results.some((result) => result.data !== undefined),
        refetch: readFailedAgain(results),
      };
    },
    [given, projects, nameOf, rowsOf],
  );
  const read = useQueries({ queries: projects.map(({ id }) => ({ ...queryOf(id), staleTime: RECORDS_FRESH_MS })), combine });
  return {
    ...read,
    projects,
    /** Every project's answer is here as it stands now. */
    isRead: list.isSuccess && !list.isFetching && read.isRead,
    isPending: list.isPending || read.isPending,
    error: list.error ?? read.error,
    hasData: list.data !== undefined && read.hasData,
    refetch: () => {
      if (list.error !== null) void list.refetch();
      read.refetch();
    },
  };
};
