import type { FolderListing } from "@contracts/projects";
import { FOLDER_FILES_PARAM, PROJECT_PATHS } from "@contracts/projects";
import { QUERY_KEYS } from "@core/constants";
import { useQuery } from "@tanstack/react-query";
import { getJson } from "../api/client";

const listingPath = (path: string | null, files: boolean): string => {
  const asked = new URLSearchParams({ ...(path === null ? {} : { path }), ...(files ? { [FOLDER_FILES_PARAM]: "1" } : {}) }).toString();
  return asked === "" ? PROJECT_PATHS.folders : `${PROJECT_PATHS.folders}?${asked}`;
};

/** The folders inside `path`, or inside the person's home when it is null, and with `files` its files too; read once `wanted`. */
export const useFolders = (path: string | null, wanted: boolean, files = false) =>
  useQuery({
    queryKey: QUERY_KEYS.folders(path, files),
    queryFn: ({ signal }) => getJson<FolderListing>(listingPath(path, files), signal),
    enabled: wanted,
  });
