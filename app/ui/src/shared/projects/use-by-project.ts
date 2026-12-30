import { useCallback, useMemo } from "react";

/** What was read of each project, found by the project's id; `none` for one that has nothing or was not read. `read` keeps the order of `projectIds`. */
export const useByProject = <T,>(projectIds: readonly string[], read: readonly (T | undefined)[], none: T): ((projectId: string) => T) => {
  const byProject = useMemo(() => new Map(projectIds.map((projectId, index) => [projectId, read[index] ?? none])), [projectIds.join("|"), read]);
  return useCallback((projectId: string) => byProject.get(projectId) ?? none, [byProject]);
};
