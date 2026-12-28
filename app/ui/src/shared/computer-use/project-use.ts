import { PROJECT_COMPUTER_USE_PATH, type ProjectComputerUse, type ShiftComputerUse } from "@contracts/computer-use";
import { QUERY_KEYS } from "@core/constants";
import { queryOptions, useQueries, useQuery } from "@tanstack/react-query";
import { useCallback, useMemo } from "react";
import { getJsonIfKnown } from "../api/client";
import { fillPath } from "../api/paths";
import { COMPUTER_USE_EVERY_MS, computerOf, limitsOf } from "./figures";

/** The answer with whatever its core leaves out read as unknown: the screens can be newer than the core that serves them. */
const completeUse = (answer: Partial<ProjectComputerUse>): ProjectComputerUse => ({
  recording: answer.recording ?? true,
  now: answer.now ?? null,
  disk: answer.disk ?? null,
  shifts: (answer.shifts ?? []).map((shift: Partial<ShiftComputerUse> & ShiftComputerUse) => ({ ...shift, limits: limitsOf(shift), firstAt: shift.firstAt ?? null })),
  unrecorded: answer.unrecorded ?? 0,
  since: answer.since ?? null,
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

/** The shift that was measured last; null when none has a figure. */
const lastMeasured = (results: readonly { readonly data: ProjectComputerUse | null | undefined }[]): (ShiftComputerUse | null)[] =>
  results.map(({ data }) => data?.shifts.find((shift) => shift.highest !== null) ?? null);

/** The shift of each of the projects that was measured last, with its highest figures; null for one with no figures. */
export const useLastMeasuredOf = (projectIds: readonly string[]): ((projectId: string) => ShiftComputerUse | null) => {
  const read = useQueries({ queries: projectIds.map(projectComputerUseQuery), combine: lastMeasured });
  const byProject = useMemo(() => new Map(projectIds.map((projectId, index) => [projectId, read[index] ?? null])), [projectIds.join("|"), read]);
  return useCallback((projectId: string) => byProject.get(projectId) ?? null, [byProject]);
};
