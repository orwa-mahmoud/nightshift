import type { FolderListing } from "@contracts/projects";
import { PROJECT_PATHS } from "@contracts/projects";
import { QUERY_KEYS } from "@core/constants";
import { useQuery } from "@tanstack/react-query";
import { getJson } from "../api/client";

/** The folders inside `path`, or inside the person's home when it is null; read once `wanted`. */
export const useFolders = (path: string | null, wanted: boolean) =>
  useQuery({
    queryKey: QUERY_KEYS.folders(path),
    queryFn: ({ signal }) => getJson<FolderListing>(path === null ? PROJECT_PATHS.folders : `${PROJECT_PATHS.folders}?path=${encodeURIComponent(path)}`, signal),
    enabled: wanted,
  });
