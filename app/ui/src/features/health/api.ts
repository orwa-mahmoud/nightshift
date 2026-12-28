import type { BuildCleared, BuildClearing, CleanHistoryEntry, CleanPass, CleanRequest, ProjectHealth, RepairResponse, SupportFile as SavedSupportFile } from "@contracts/health";
import { HEALTH_PATHS, HEALTH_STATES } from "@contracts/health";
import { PROJECT_STATES, type ProjectSummary } from "@contracts/projects";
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

/** Clears what a build makes again in one worktree; the worktree itself stays. */
export const clearBuild = (projectId: string, path: string) =>
  sendJson<BuildCleared>(fillPath(HEALTH_PATHS.storage, { projectId }), "POST", { path } satisfies BuildClearing);

const runRepair = (projectId: string, fix: readonly string[]) => sendJson<RepairResponse>(fillPath(HEALTH_PATHS.repairs, { projectId }), "POST", { fix });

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
