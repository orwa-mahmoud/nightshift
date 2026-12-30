import { CATALOG_KEY_PARAM, CATALOGS_PATHS, type ProfileApplyTarget, type ProfileReview, type ProfileReviewTarget } from "@contracts/catalogs";
import { QUERY_KEYS } from "@core/constants";
import { getJson, sendJson } from "@shared/api/client";
import { fillPath } from "@shared/api/paths";
import { PERSON_CLICK } from "@shared/delegation/api";
import { refreshRecords } from "@shared/projects/records";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

/** The review of one profile: in one project, or in every project for one of the person's own. */
const addressOf = (projectId: string | null, profile: string): string =>
  `${projectId === null ? CATALOGS_PATHS.commonProfileReview : fillPath(CATALOGS_PATHS.profileReview, { projectId })}?${new URLSearchParams({ [CATALOG_KEY_PARAM]: profile }).toString()}`;

/** The plans and shifts that hold an older copy of a profile, and what applying it would change in each. */
export const useProfileReview = (projectId: string | null, profile: string) =>
  useQuery({ queryKey: QUERY_KEYS.profileReview(projectId, profile), queryFn: ({ signal }) => getJson<ProfileReview>(addressOf(projectId, profile), signal) });

/** Applies a profile to the plans and shifts the person ticked. What they changed there by hand stays. */
export const useApplyProfile = (projectId: string | null, profile: string) => {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (targets: readonly ProfileApplyTarget[]) => sendJson<ProfileReview>(addressOf(projectId, profile), "POST", { targets }, undefined, PERSON_CLICK),
    onSuccess: (review, targets) => {
      queryClient.setQueryData(QUERY_KEYS.profileReview(projectId, profile), review);
      const projects = new Set(targets.map((target) => target.projectId ?? projectId ?? undefined));
      return Promise.all([...projects].map((id) => refreshRecords(queryClient, id)));
    },
  });
};

/** Names one target among all of them. */
export const targetKey = ({ projectId, kind, id }: Pick<ProfileReviewTarget, "projectId" | "kind" | "id">): string => [projectId, kind, id].join("/");
