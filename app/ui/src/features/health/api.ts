import type { CleanHistoryEntry, CleanPass, CleanRequest, ProjectHealth, LeftWorktreesResponse, ProjectStorage, RepairResponse, SupportFile as SavedSupportFile, WorktreeRemoval } from "@contracts/health";
import { HEALTH_PATHS, HEALTH_STATES, STORAGE_COLOURS, STORAGE_STATES } from "@contracts/health";
import { COMPUTER_USE_EVERY_MS } from "@shared/computer-use/figures";
import { PROJECT_STATES, type ProjectSummary } from "@contracts/projects";
import type { Cleaning, CleaningAnswer, PromoteAnswer, PromoteRequest, PulledAcceptance, Room, SharingChange, SharingChangeAnswer, SharingState } from "@contracts/sharing";
import { SHARING_PATHS } from "@contracts/sharing";
import { PERSON_CLICK } from "@shared/delegation/api";
import { QUERY_KEYS } from "@core/constants";
import { getJson, sendJson } from "@shared/api/client";
import { fillPath } from "@shared/api/paths";
import { takeAnswer } from "@shared/api/take-answer";
import { useProjects } from "@shared/projects/use-projects";
import { useMutation, useQueries, useQuery, useQueryClient } from "@tanstack/react-query";

const projectHealthQuery = (projectId: string) => ({ queryKey: QUERY_KEYS.projectHealth(projectId), queryFn: ({ signal }: { readonly signal: AbortSignal }) => getJson<ProjectHealth>(fillPath(HEALTH_PATHS.project, { projectId }), signal) });

/** A project whose health could not be asked for: said in its own line, beside the ones that answered. */
const unreadHealth = ({ id, name }: ProjectSummary): ProjectHealth => ({ projectId: id, name, state: HEALTH_STATES.failed, reports: [], detail: null });

/**
 * Every listed project's health, each read on its own, so one that takes long or fails holds back no other.
 * Doctor only reads, so asking changes nothing.
 */
export const useHealth = () => {
  const list = useProjects();
  const listed = (list.data?.projects ?? []).filter((project) => project.state !== PROJECT_STATES.missing);
  const reads = useQueries({ queries: listed.map((project) => projectHealthQuery(project.id)) });
  return {
    read: listed.flatMap((project, index) => {
      const read = reads[index];
      if (read?.data !== undefined) return [read.data];
      return read?.isError === true ? [unreadHealth(project)] : [];
    }),
    /** The projects still being read. */
    reading: listed.filter((_, index) => reads[index]?.isPending === true),
    isPending: list.isPending,
    isFetching: reads.some((read) => read.isFetching),
    error: list.error,
    refetch: () => Promise.all([list, ...reads].map((read) => read.refetch())),
  };
};

/** One project's health. */
export const useProjectHealth = (projectId: string) =>
  useQuery(projectHealthQuery(projectId));

const STORAGE_STATE_WORDS: ReadonlySet<string> = new Set(Object.values(STORAGE_STATES));
const STORAGE_COLOUR_WORDS: ReadonlySet<string> = new Set(Object.values(STORAGE_COLOURS));

/** Whether an answer is a project's storage, and not another call's body. */
export const isProjectStorage = (value: unknown): value is ProjectStorage => {
  if (typeof value !== "object" || value === null) return false;
  const answer = value as { state?: unknown; colour?: unknown };
  return typeof answer.state === "string" && STORAGE_STATE_WORDS.has(answer.state) && typeof answer.colour === "string" && STORAGE_COLOUR_WORDS.has(answer.colour);
};

const waitingForStorage = (data: ProjectStorage | undefined): boolean =>
  data !== undefined && (data.state === STORAGE_STATES.unmeasured || (data.state === STORAGE_STATES.measured && data.parts === null));

/** How much room a project's Nightshift folder takes. The last figure shows at once; a first look asks again until it is there. */
export const useProjectStorage = (projectId: string) =>
  useQuery({
    queryKey: QUERY_KEYS.projectStorage(projectId),
    queryFn: async ({ signal }) => {
      const answer = await getJson<unknown>(fillPath(HEALTH_PATHS.storage, { projectId }), signal);
      if (!isProjectStorage(answer)) throw new Error("the storage answer is not a project's storage");
      return answer;
    },
    refetchInterval: ({ state }) => (waitingForStorage(state.data) ? COMPUTER_USE_EVERY_MS : false),
  });

const runRepair = (projectId: string, fix: readonly string[]) => sendJson<RepairResponse>(fillPath(HEALTH_PATHS.repairs, { projectId }), "POST", { fix });

/** The worktrees the project's shifts left. */
export const useLeftWorktrees = (projectId: string) =>
  useQuery({ queryKey: QUERY_KEYS.leftWorktrees(projectId), queryFn: ({ signal }) => getJson<LeftWorktreesResponse>(fillPath(HEALTH_PATHS.worktrees, { projectId }), signal) });

export const removeWorktree = (projectId: string, path: string) => sendJson<WorktreeRemoval>(fillPath(HEALTH_PATHS.worktrees, { projectId }), "POST", { path });

/** Saves a support file in the project. It is sent nowhere. */
export const saveSupportFile = (projectId: string) => sendJson<SavedSupportFile>(fillPath(HEALTH_PATHS.support, { projectId }), "POST", {});

/** Runs one fix a finding names, and shows the project's findings as they stand after it. */
export const useRepair = (projectId: string) => {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (fix: readonly string[]) => runRepair(projectId, fix),
    onSuccess: (response) => {
      takeAnswer(queryClient, QUERY_KEYS.projectHealth(projectId), response.health);
      return queryClient.invalidateQueries({ queryKey: QUERY_KEYS.health });
    },
  });
};

/** What Cleaner would take in a project, or in one of its shifts; null for every shift. A preview changes nothing. */
export const previewClean = (projectId: string, run: string | null) => {
  const path = fillPath(HEALTH_PATHS.clean, { projectId });
  return getJson<CleanPass>(run === null ? path : `${path}?${new URLSearchParams({ shift: run }).toString()}`);
};

export const useCleanPreview = (projectId: string, run: string | null) =>
  useQuery({ queryKey: QUERY_KEYS.cleanPreview(projectId, run), queryFn: () => previewClean(projectId, run) });

/** Removes what Cleaner finds now, in one shift or, with null, in every shift; answers what it did. */
export const applyClean = (projectId: string, run: string | null) =>
  sendJson<CleanPass>(fillPath(HEALTH_PATHS.clean, { projectId }), "POST", (run === null ? {} : { shift: run }) satisfies CleanRequest);

/** Every Cleaner pass the project's shifts recorded, newest first. */
export const useCleanHistory = (projectId: string) =>
  useQuery({ queryKey: QUERY_KEYS.cleanHistory(projectId), queryFn: ({ signal }) => getJson<{ entries: CleanHistoryEntry[] }>(fillPath(HEALTH_PATHS.cleanHistory, { projectId }), signal) });

/** The project's sharing as `ns share` reads it. Reading changes nothing. */
export const readSharing = (projectId: string) => getJson<SharingState>(fillPath(SHARING_PATHS.sharing, { projectId }));

export const useSharing = (projectId: string) => useQuery({ queryKey: QUERY_KEYS.sharing(projectId), queryFn: () => readSharing(projectId) });

/** A change of sharing: its preview, or with `apply` the managed ignore block rewritten. Nothing is staged either way. */
export const changeSharing = (projectId: string, change: SharingChange) =>
  sendJson<SharingChangeAnswer>(fillPath(SHARING_PATHS.change, { projectId }), "POST", change, undefined, change.apply ? PERSON_CLICK : {});

/** Accepts pulled rules, plans or catalogs, so they bind from now on: the person's own click only. */
export const acceptPulled = (projectId: string, acceptance: PulledAcceptance) => sendJson<SharingState>(fillPath(SHARING_PATHS.accept, { projectId }), "POST", acceptance, undefined, PERSON_CLICK);

/** Writes the records chosen without what names the person's computer: the person's own click only. */
export const cleanRecords = (projectId: string, cleaning: Cleaning) => sendJson<CleaningAnswer>(fillPath(SHARING_PATHS.clean, { projectId }), "POST", cleaning, undefined, PERSON_CLICK);

/** Where the person's room is, and whether it keeps its own history. */
export const useRoom = (projectId: string) => useQuery({ queryKey: QUERY_KEYS.room(projectId), queryFn: ({ signal }) => getJson<Room>(fillPath(SHARING_PATHS.room, { projectId }), signal) });

/** Promoting a personal record into the shared tree: its preview, or with `apply` the copy, never staged. */
export const promoteRecord = (projectId: string, request: PromoteRequest) =>
  sendJson<PromoteAnswer>(fillPath(SHARING_PATHS.promote, { projectId }), "POST", request, undefined, request.apply ? PERSON_CLICK : {});

/** Makes the room its own Git repository, local only: the person's own click only. */
export const keepRoomHistory = (projectId: string) => sendJson<Room>(fillPath(SHARING_PATHS.roomHistory, { projectId }), "POST", {}, undefined, PERSON_CLICK);
