import type { ActionDispute, KeyChange, KeysResponse, VerifyResponse } from "@contracts/attestation";
import { ATTESTATION_PATHS } from "@contracts/attestation";
import { QUERY_KEYS } from "@core/constants";
import { getJson, sendJson } from "@shared/api/client";
import { fillPath } from "@shared/api/paths";
import { PERSON_CLICK } from "@shared/delegation/api";
import { type QueryClient, useQuery } from "@tanstack/react-query";

/** The claims in the person's name that do not verify, each classified as on the full list. */
export type AlertsResponse = Pick<VerifyResponse, "actions">;


export const readAlerts = (projectId: string) => getJson<AlertsResponse>(fillPath(ATTESTATION_PATHS.alerts, { projectId }));

export const readKeys = (projectId: string) => getJson<KeysResponse>(fillPath(ATTESTATION_PATHS.keys, { projectId }));


export const useAlerts = (projectId: string) => useQuery({ queryKey: QUERY_KEYS.attestationAlerts(projectId), queryFn: () => readAlerts(projectId) });

export const useKeys = (projectId: string) => useQuery({ queryKey: QUERY_KEYS.attestationKeys(projectId), queryFn: () => readKeys(projectId) });

/**
 * Records a dispute as a new signed action; the original is kept. The person's own click carries
 * their header so the server signs it with their key; an agent's dispute goes without it and is
 * signed as the agent.
 */
export const sendDispute = (projectId: string, dispute: ActionDispute, byPerson: boolean) =>
  sendJson<unknown>(fillPath(ATTESTATION_PATHS.dispute, { projectId }), "POST", dispute, undefined, byPerson ? PERSON_CLICK : {});

/** Registers, rotates, revokes or trusts a key, or grants one to an agent: only ever from the person's own click. */
export const sendKeyChange = (projectId: string, change: KeyChange) =>
  sendJson<unknown>(fillPath(ATTESTATION_PATHS.keyChange, { projectId }), "POST", change, undefined, PERSON_CLICK);

/** A dispute or a key change can move any action's classification, so the list, the alerts and the keys are read again. */
export const refreshAttestation = (queryClient: QueryClient, projectId: string): Promise<void> =>
  queryClient.invalidateQueries({ queryKey: QUERY_KEYS.attestation(projectId) });
