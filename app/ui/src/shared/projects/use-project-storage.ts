import { HEALTH_PATHS, STORAGE_COLOURS, STORAGE_STATES, type ProjectStorage } from "@contracts/health";
import { QUERY_KEYS } from "@core/constants";
import { getJson } from "@shared/api/client";
import { fillPath } from "@shared/api/paths";
import { queryOptions, useQueries, useQuery } from "@tanstack/react-query";
import { useCallback, useMemo } from "react";

const STORAGE_STATE_WORDS: ReadonlySet<string> = new Set(Object.values(STORAGE_STATES));
const STORAGE_COLOUR_WORDS: ReadonlySet<string> = new Set(Object.values(STORAGE_COLOURS));

/** Whether an answer is a project's storage, and not another call's body. */
export const isProjectStorage = (value: unknown): value is ProjectStorage => {
  if (typeof value !== "object" || value === null) return false;
  const answer = value as { state?: unknown; colour?: unknown };
  return typeof answer.state === "string" && STORAGE_STATE_WORDS.has(answer.state) && typeof answer.colour === "string" && STORAGE_COLOUR_WORDS.has(answer.colour);
};

/** How often a figure that is being measured is asked for again. */
const MEASURING_EVERY_MS = 5_000;

const waitingForStorage = (data: ProjectStorage | undefined): boolean =>
  data !== undefined && (data.state === STORAGE_STATES.unmeasured || (data.state === STORAGE_STATES.measured && (data.due || data.parts === null)));

const projectStorageQuery = (projectId: string) =>
  queryOptions({
    queryKey: QUERY_KEYS.projectStorage(projectId),
    queryFn: async ({ signal }) => {
      const answer = await getJson<unknown>(fillPath(HEALTH_PATHS.storage, { projectId }), signal);
      if (!isProjectStorage(answer)) throw new Error("the storage answer is not a project's storage");
      return answer;
    },
    refetchInterval: ({ state }) => (waitingForStorage(state.data) ? MEASURING_EVERY_MS : false),
  });

/** How much room a project's Nightshift folder takes. The last figure shows at once; a first look asks again until it is there. */
export const useProjectStorage = (projectId: string) => useQuery(projectStorageQuery(projectId));

const bytesRead = (results: readonly { readonly data: ProjectStorage | undefined }[]) => results.map(({ data }) => (data?.state === STORAGE_STATES.measured ? data.bytes : null));

/** How many bytes each of the projects takes; null for one that is not measured. */
export const useStorageOf = (projectIds: readonly string[]): ((projectId: string) => number | null) => {
  const read = useQueries({ queries: projectIds.map(projectStorageQuery), combine: bytesRead });
  const byProject = useMemo(() => new Map(projectIds.map((projectId, index) => [projectId, read[index] ?? null])), [projectIds.join("|"), read]);
  return useCallback((projectId: string) => byProject.get(projectId) ?? null, [byProject]);
};
