import type { KeysResponse, VerifyResponse } from "@contracts/attestation";
import { ACTION_KINDS, NO_ARGUMENTS } from "@contracts/catalog";
import { useAction } from "@shared/catalog/context";
import { useQueryClient } from "@tanstack/react-query";
import { type AlertsResponse, refreshAttestation, sendDispute } from "./api";
import { actionIdArgument, disputeArgument } from "./requests";
import { enumOf } from "@shared/catalog/arguments";

const LIMITS = "A signature says who signed an action, not that the work is complete; this clone knows only the revocations it has seen.";

/**
 * What an agent may do with the open project's signed actions: read them, the alerts and the keys,
 * inspect one, and dispute one. A dispute an agent records is signed as the agent, never with the
 * person's key. Key changes are not here at all: only the person's own click makes one.
 */
export const useAttestationActions = (projectId: string, verification: VerifyResponse | undefined, alerts: AlertsResponse | undefined, keys: KeysResponse | undefined): void => {
  const queryClient = useQueryClient();
  const known = (verification?.actions ?? []).map((action) => action.payload.actionId);
  const actionIdOf = { type: "string", enum: enumOf(known), description: "The action's id." } as const;

  useAction(
    () => ({
      descriptor: {
        key: "attestation.list",
        kind: ACTION_KINDS.read,
        description: `List every action recorded in the open project, each classified as unsigned, unknown, invalid, revoked, verified, disputed or stale, with why, who signed, where Git says it came from, conflicting approvals, and the history this clone is missing. ${LIMITS}`,
        arguments: NO_ARGUMENTS,
      },
      isAvailable: () => verification !== undefined,
      run: () => verification,
    }),
    [projectId, verification],
  );

  useAction(
    () => ({
      descriptor: {
        key: "attestation.alerts",
        kind: ACTION_KINDS.read,
        description: "List the claims made in the person's name in the open project that do not verify.",
        arguments: NO_ARGUMENTS,
      },
      isAvailable: () => alerts !== undefined,
      run: () => alerts,
    }),
    [projectId, alerts],
  );

  useAction(
    () => ({
      descriptor: {
        key: "attestation.keys",
        kind: ACTION_KINDS.read,
        description: "List the roster's keys in the open project, revoked ones included: whose, which kind, its fingerprint, who authorized it, and whether the person compared it themselves. Only the person changes keys.",
        arguments: NO_ARGUMENTS,
      },
      isAvailable: () => keys !== undefined,
      run: () => keys,
    }),
    [projectId, keys],
  );

  useAction(
    () => ({
      descriptor: {
        key: "attestation.inspect",
        kind: ACTION_KINDS.read,
        description: "Read one action in full: the exact payload its signature covers, its classification and why, and where Git says it came from.",
        arguments: { type: "object", properties: { actionId: actionIdOf }, required: ["actionId"], additionalProperties: false },
      },
      isAvailable: () => known.length > 0,
      run: (args) => {
        const actionId = actionIdArgument(args, known);
        return verification?.actions.find((action) => action.payload.actionId === actionId);
      },
    }),
    [projectId, verification],
  );

  useAction(
    () => ({
      descriptor: {
        key: "attestation.dispute",
        kind: ACTION_KINDS.write,
        description: "Dispute one action: the dispute is recorded as a new action signed as you, the agent, and the original stays as it was.",
        on: { projectId },
        arguments: {
          type: "object",
          properties: { actionId: actionIdOf, reason: { type: "string", description: "Why the action is disputed, in words a person reads." } },
          required: ["actionId", "reason"],
          additionalProperties: false,
        },
      },
      isAvailable: () => known.length > 0,
      run: async (args) => {
        const result = await sendDispute(projectId, disputeArgument(args, known), false);
        await refreshAttestation(queryClient, projectId);
        return result;
      },
    }),
    [projectId, verification],
  );
};
