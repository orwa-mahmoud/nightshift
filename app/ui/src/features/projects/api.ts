import { API_PATHS, HTTP_STATUS } from "@contracts/api";
import type { PluginStatus } from "@contracts/plugin";
import type { AddProjectRequest, AddProjectResponse, FolderListing, FoundProjectsResponse, SetupRequest, SetupResponse } from "@contracts/projects";
import { PROJECT_PATHS } from "@contracts/projects";
import { type ProjectRemoval, type PurgeRefused, type PurgeRequest, type PurgeResponse, REMOVAL_PATHS } from "@contracts/removal";
import { QUERY_KEYS } from "@core/constants";
import { ApiError, getJson, getJsonIfKnown, sendJson } from "@shared/api/client";
import { fillPath } from "@shared/api/paths";
import { isRecord } from "@shared/catalog/arguments";
import { PERSON_CLICK } from "@shared/delegation/api";
import { queryOptions, useQuery } from "@tanstack/react-query";

export const usePlugin = () =>
  useQuery({ queryKey: QUERY_KEYS.plugin, queryFn: ({ signal }) => getJson<PluginStatus>(API_PATHS.plugin, signal) });

export const useFolders = (path: string | null, wanted: boolean) =>
  useQuery({
    queryKey: QUERY_KEYS.folders(path),
    queryFn: ({ signal }) => getJson<FolderListing>(path === null ? PROJECT_PATHS.folders : `${PROJECT_PATHS.folders}?path=${encodeURIComponent(path)}`, signal),
    enabled: wanted,
  });

/** Nightshift projects the agents have worked in that the list does not hold yet. */
export const useFoundProjects = (wanted: boolean) =>
  useQuery({
    queryKey: QUERY_KEYS.foundProjects,
    queryFn: ({ signal }) => getJson<FoundProjectsResponse>(PROJECT_PATHS.found, signal),
    enabled: wanted,
  });

export const addProject = (request: AddProjectRequest) => sendJson<AddProjectResponse>(PROJECT_PATHS.add, "POST", request);

export const removeProject = (projectId: string) => sendJson<undefined>(PROJECT_PATHS.remove, "POST", { projectId });

/** What deleting a project's Nightshift files takes and what stays; null from a core that cannot tell. It changes nothing. */
export const readRemoval = (projectId: string, signal?: AbortSignal) => getJsonIfKnown<ProjectRemoval>(fillPath(REMOVAL_PATHS.removal, { projectId }), signal);

/** The same, read fresh each time the person opens the dialog or comes back to it, since work goes on meanwhile. */
export const removalQuery = (projectId: string) =>
  queryOptions({ queryKey: QUERY_KEYS.removal(projectId), queryFn: ({ signal }) => readRemoval(projectId, signal), gcTime: 0, staleTime: 0, refetchOnWindowFocus: true });

/** Deletes a project's Nightshift files and takes it off the list, on the person's own click. */
export const purgeProject = (request: PurgeRequest) => sendJson<PurgeResponse>(REMOVAL_PATHS.purge, "POST", request, undefined, PERSON_CLICK);

const isPurgeRefused = (body: unknown): body is PurgeRefused => isRecord(body) && "why" in body && "removal" in body;

/** Why a deletion was refused before anything was touched; null for any other failure. */
export const purgeRefusedOf = (error: unknown): PurgeRefused | null => (error instanceof ApiError && error.status === HTTP_STATUS.conflict && isPurgeRefused(error.body) ? error.body : null);

/** Sets a listed project up by `ns setup-project`, with the choices named and the shipped value for the rest. */
export const setUpProject = (request: SetupRequest) => sendJson<SetupResponse>(PROJECT_PATHS.setup, "POST", request);
