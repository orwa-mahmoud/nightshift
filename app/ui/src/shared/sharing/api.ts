import type { SharingState } from "@contracts/sharing";
import { SHARING_PATHS } from "@contracts/sharing";
import { QUERY_KEYS } from "@core/constants";
import { useQuery } from "@tanstack/react-query";
import { getJson } from "../api/client";
import { fillPath } from "../api/paths";

/** The project's sharing as `ns share` reads it. Reading changes nothing. */
export const readSharing = (projectId: string) => getJson<SharingState>(fillPath(SHARING_PATHS.sharing, { projectId }));

export const useSharing = (projectId: string) => useQuery({ queryKey: QUERY_KEYS.sharing(projectId), queryFn: () => readSharing(projectId) });
