import { ERROR_CODES, HTTP_STATUS } from "@contracts/api";
import { type AcceptLinkRequest, type AcceptLinkResponse, PROJECT_PATHS, type RecordsRequest, type RecordsResponse } from "@contracts/projects";
import { NOT_RECORD_KEYS, PROGRESS_KEYS, QUERY_KEYS } from "@core/constants";
import { ApiError, sendJson } from "@shared/api/client";
import { PERSON_CLICK } from "@shared/delegation/api";
import { type Query, type QueryClient, skipToken, useQuery } from "@tanstack/react-query";
import { projectsQuery } from "./use-projects";

/** A change of a project's records folder: how, and to which folder. */
export type RecordsChange = Omit<RecordsRequest, "projectId" | "apply">;

/** A change the dialog opens at, already filled in; without a folder the person still names one. */
export type RecordsStart = Pick<RecordsChange, "way" | "folder">;

const askRecords = (request: RecordsRequest) => sendJson<RecordsResponse>(PROJECT_PATHS.records, "POST", request);

/** What a change would do, or what stands in its way; nothing changes. */
export const previewRecords = (projectId: string, change: RecordsChange) => askRecords({ ...change, projectId, apply: false });

/** What `change` would do, read again each time the person comes back to the window, since folders change outside the app; nothing is read while it is null. */
export const useRecordsPreview = (projectId: string, change: RecordsChange | null) =>
  useQuery({
    queryKey: [...QUERY_KEYS.projects, "records", projectId, change],
    queryFn: change === null ? skipToken : () => previewRecords(projectId, change),
    gcTime: 0,
    staleTime: 0,
    refetchOnWindowFocus: true,
  });

/** The failure of a change of a project's records that `ns` refused, with its own reason. */
export const recordsRefused = (path: string, said: string): ApiError => new ApiError(ERROR_CODES.nsRefused, HTTP_STATUS.conflict, path, undefined, said);

/** Makes a change; one that was not made fails with the reason. */
export const changeRecords = async (projectId: string, change: RecordsChange): Promise<RecordsResponse> => {
  const answer = await askRecords({ ...change, projectId, apply: true });
  if (!answer.done) throw recordsRefused(PROJECT_PATHS.records, answer.said);
  return answer;
};

/** Accepts a project's own link that leads outside it, on the person's own click. */
export const acceptLink = (request: AcceptLinkRequest) => sendJson<AcceptLinkResponse>(PROJECT_PATHS.acceptLink, "POST", request, undefined, PERSON_CLICK);

/** What a change of the person's list touches: the list, which folders are on it, and which project a conversation is in. */
const LISTED = [QUERY_KEYS.projects, QUERY_KEYS.everyFolder, QUERY_KEYS.chatSessions];

/** Reads again everything that shows which projects are on the list. */
export const refreshProjects = (queryClient: QueryClient): void => {
  for (const queryKey of LISTED) void queryClient.invalidateQueries({ queryKey });
};

/** Reads again what shows a project's records and `counts`; with a project named, nothing that shows another one's alone. */
const refreshThose = (queryClient: QueryClient, projectId: string | undefined, counts: (first: string) => boolean): Promise<void> => {
  const others = new Set<unknown>(projectId === undefined ? [] : queryClient.getQueryData(projectsQuery.queryKey)?.projects.map(({ id }) => id).filter((id) => id !== projectId));
  const shows = ({ queryKey }: Query): boolean => !NOT_RECORD_KEYS.has(String(queryKey[0])) && counts(String(queryKey[0])) && !queryKey.some((part) => others.has(part));
  return queryClient.invalidateQueries({ predicate: shows });
};

/** Reads again everything that shows a project's records; with a project named, nothing that shows another one's alone. */
export const refreshRecords = (queryClient: QueryClient, projectId?: string): Promise<void> => refreshThose(queryClient, projectId, () => true);

/** The least time between two refreshes of one project's records. */
export const REFRESH_PAUSE_MS = 2000;

/** The same for its health, which looks through the whole project each time. */
export const HEALTH_PAUSE_MS = 30_000;

/** Runs `refresh` for a project at its first change, and once more after `pauseMs` for all that came meanwhile, with whether each of them was only a shift going on. */
const inTurns = (pauseMs: number, refresh: (projectId: string, progress: boolean) => Promise<void>): ((projectId: string, progress: boolean) => void) => {
  const waiting = new Map<string, boolean | null>();
  const follow = async (projectId: string): Promise<void> => {
    for (let progress = waiting.get(projectId); typeof progress === "boolean"; progress = waiting.get(projectId)) {
      waiting.set(projectId, null);
      await Promise.all([refresh(projectId, progress), new Promise((resolve) => { setTimeout(resolve, pauseMs); })]);
    }
    waiting.delete(projectId);
  };
  return (projectId, progress) => {
    const before = waiting.get(projectId);
    waiting.set(projectId, progress && before !== false);
    if (before === undefined) void follow(projectId);
  };
};

/**
 * Follows the changes of each project's records. The first change shows at once. Those that come while its
 * reads run, or right after, show together once those are done, so an agent that writes all night neither
 * keeps the app reading nor restarts a slow read before it answers. While a shift only goes on with its work,
 * nothing is read that does not follow from that.
 */
export const followRecords = (queryClient: QueryClient): ((projectId: string, progress?: boolean) => void) => {
  const isHealth = (first: string): boolean => first === QUERY_KEYS.health[0];
  const records = inTurns(REFRESH_PAUSE_MS, (projectId, progress) => refreshThose(queryClient, projectId, (first) => !isHealth(first) && (!progress || PROGRESS_KEYS.has(first))));
  const health = inTurns(HEALTH_PAUSE_MS, (projectId) => refreshThose(queryClient, projectId, isHealth));
  return (projectId, progress = false) => {
    records(projectId, progress);
    health(projectId, progress);
  };
};
