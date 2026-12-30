import type { MemoriesResponse, ReviewRequest, ReviewResponse, ReviewSize, ReviewStarted, ToldFile, ToldFileChange, ToldResponse } from "@contracts/told";
import { REVIEW_STATES, TOLD_FILE_PARAM, TOLD_PATHS } from "@contracts/told";
import { QUERY_KEYS } from "@core/constants";
import { type QueryClient, useQuery } from "@tanstack/react-query";
import { getJson, sendJson } from "../api/client";

/** Whose list it is: a conversation's of the app, or that of the agent working a shift. */
export type ToldOf = { readonly sessionId: string } | { readonly projectId: string; readonly shiftId: string };

const addressOf = (of: ToldOf): string => ("sessionId" in of ? TOLD_PATHS.session(of.sessionId) : TOLD_PATHS.shift(of.projectId, of.shiftId));
const keyOf = (of: ToldOf) => ("sessionId" in of ? QUERY_KEYS.toldSession(of.sessionId) : QUERY_KEYS.toldShift(of.projectId, of.shiftId));
const fileAddress = (path: string): string => `${TOLD_PATHS.file}?${TOLD_FILE_PARAM}=${encodeURIComponent(path)}`;

/** What the agent was told, read afresh each time the list is opened. */
export const useTold = (of: ToldOf) => useQuery({ queryKey: keyOf(of), queryFn: ({ signal }) => getJson<ToldResponse>(addressOf(of), signal), staleTime: 0 });

export const useMemories = () => useQuery({ queryKey: QUERY_KEYS.memories, queryFn: ({ signal }) => getJson<MemoriesResponse>(TOLD_PATHS.memories, signal) });

/** One file of the lists, as it is on disk now; nothing is asked while `path` is null. */
export const useToldFile = (path: string | null) =>
  useQuery({
    queryKey: QUERY_KEYS.toldFile(path ?? ""),
    queryFn: ({ signal }) => getJson<ToldFile>(fileAddress(path ?? ""), signal),
    enabled: path !== null,
    staleTime: 0,
    // What is being changed stays as it was opened; the server refuses a change to a file that moved on.
    refetchOnWindowFocus: false,
  });

export const saveToldFile = (change: ToldFileChange) => sendJson<ToldFile>(TOLD_PATHS.file, "PUT", change);

export const deleteToldFile = (path: string) => sendJson<unknown>(fileAddress(path), "DELETE");

/** How often a review is looked at while its reviewer reads. */
const REVIEW_POLL_MS = 2_000;

/** How much the agent `host` would read; nothing is asked until one is chosen. */
export const useReviewSize = (of: ToldOf, everyAgent: boolean, host: string | null) =>
  useQuery({
    queryKey: QUERY_KEYS.toldReviewSize(addressOf(of), everyAgent, host ?? ""),
    queryFn: () => sendJson<ReviewSize>(TOLD_PATHS.reviewSize, "POST", { ...of, everyAgent, host }),
    enabled: host !== null,
  });

export const startReview = (request: ReviewRequest) => sendJson<ReviewStarted>(TOLD_PATHS.reviews, "POST", request);

/** What a reviewer found, followed until it is done. */
export const useReview = (sessionId: string) =>
  useQuery({
    queryKey: QUERY_KEYS.toldReview(sessionId),
    queryFn: ({ signal }) => getJson<ReviewResponse>(TOLD_PATHS.review(sessionId), signal),
    staleTime: 0,
    refetchInterval: ({ state }) => (state.data?.state === REVIEW_STATES.reading ? REVIEW_POLL_MS : false),
  });

export const acceptEdit = (sessionId: string, key: string) => sendJson<ReviewResponse>(TOLD_PATHS.accept(sessionId), "POST", { key });

/** After a file changed or went: every list is read again. The file itself is, too, unless it went. */
export const refreshTold = async (queryClient: QueryClient, gone?: string): Promise<void> => {
  if (gone !== undefined) queryClient.removeQueries({ queryKey: QUERY_KEYS.toldFile(gone) });
  await queryClient.invalidateQueries({ queryKey: QUERY_KEYS.told });
};
