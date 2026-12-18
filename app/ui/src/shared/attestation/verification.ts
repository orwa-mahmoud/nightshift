import type { Verification, VerifiedAction, VerifyResponse } from "@contracts/attestation";
import { ATTESTATION_PATHS, VERIFICATIONS } from "@contracts/attestation";
import { QUERY_KEYS } from "@core/constants";
import { useQuery } from "@tanstack/react-query";
import { getJson } from "../api/client";
import { fillPath } from "../api/paths";

/** One colour per classification, none shared, so no two states read alike. */
export const VERIFICATION_COLOURS: Readonly<Record<Verification, string>> = {
  unsigned: "gray",
  unknown: "orange",
  invalid: "red",
  revoked: "grape",
  verified: "teal",
  disputed: "pink",
  stale: "yellow",
};

/** How many actions each classification holds, every classification named, so none is left out of a summary. */
export const countsOf = (actions: readonly VerifiedAction[]): Readonly<Record<Verification, number>> => {
  const counts = Object.fromEntries(VERIFICATIONS.map((verification) => [verification, 0])) as Record<Verification, number>;
  for (const action of actions) counts[action.verification] += 1;
  return counts;
};

/** Every action in the project as `ns verify` classifies it now. */
export const readVerification = (projectId: string) => getJson<VerifyResponse>(fillPath(ATTESTATION_PATHS.verify, { projectId }));

export const useVerification = (projectId: string) => useQuery({ queryKey: QUERY_KEYS.attestation(projectId), queryFn: () => readVerification(projectId) });

/** The actions that name one of `targets`, a record's own ids. */
export const actionsOn = (actions: readonly VerifiedAction[], targets: readonly string[]): readonly VerifiedAction[] =>
  actions.filter((action) => action.payload.targets.some((target) => targets.includes(target)));
