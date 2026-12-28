import { type ComputerFigures, PROJECT_COMPUTER_USE_PATH, type ProjectComputerUse } from "@contracts/computer-use";
import { QUERY_KEYS } from "@core/constants";
import { queryOptions, useQueries, useQuery } from "@tanstack/react-query";
import { useCallback, useMemo } from "react";
import { getJsonIfKnown } from "../api/client";
import { fillPath } from "../api/paths";
import { COMPUTER_USE_EVERY_MS, computerOf } from "./figures";

/** The answer with whatever its core leaves out read as unknown: the screens can be newer than the core that serves them. */
const completeUse = (answer: Partial<ProjectComputerUse>): ProjectComputerUse => ({
  recording: answer.recording ?? true,
  now: answer.now ?? null,
  disk: answer.disk ?? null,
  shifts: answer.shifts ?? [],
  computer: computerOf(answer),
});

/** What a project's shifts use of the computer; null from an older core, which has no such answer. */
export const readProjectComputerUse = async (projectId: string, signal?: AbortSignal): Promise<ProjectComputerUse | null> => {
  const answer = await getJsonIfKnown<Partial<ProjectComputerUse>>(fillPath(PROJECT_COMPUTER_USE_PATH, { projectId }), signal);
  return answer === null ? null : completeUse(answer);
};

const projectComputerUseQuery = (projectId: string) =>
  queryOptions({
    queryKey: QUERY_KEYS.projectComputerUse(projectId),
    queryFn: ({ signal }) => readProjectComputerUse(projectId, signal),
  });

/** What a project's shifts use of the computer; `live` has it read again and again, for as long as the core knows it. */
export const useProjectComputerUse = (projectId: string, live: boolean) =>
  useQuery({
    ...projectComputerUseQuery(projectId),
    refetchInterval: ({ state }) => (live && state.data !== null ? COMPUTER_USE_EVERY_MS : false),
  });

/** The highest figures of the shift that was measured last; null when none has any. */
const lastHighest = (results: readonly { readonly data: ProjectComputerUse | null | undefined }[]): (ComputerFigures | null)[] =>
  results.map(({ data }) => data?.shifts.find((shift) => shift.highest !== null)?.highest ?? null);

/** What the last shift of each of the projects used of the computer at its highest; null for one with no figures. */
export const useLastHighestOf = (projectIds: readonly string[]): ((projectId: string) => ComputerFigures | null) => {
  const read = useQueries({ queries: projectIds.map(projectComputerUseQuery), combine: lastHighest });
  const byProject = useMemo(() => new Map(projectIds.map((projectId, index) => [projectId, read[index] ?? null])), [projectIds.join("|"), read]);
  return useCallback((projectId: string) => byProject.get(projectId) ?? null, [byProject]);
};
