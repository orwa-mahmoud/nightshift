import type { AuthorityAnswer, AuthorityRequest, Delegation, DelegationChange, FindResponse } from "@contracts/delegation";
import { DELEGATION_PATHS, PERSON_CLICK_HEADER } from "@contracts/delegation";
import { QUERY_KEYS } from "@core/constants";
import { type QueryClient, useQuery } from "@tanstack/react-query";
import { getJson, sendJson } from "../api/client";

/** What a request the person clicked carries, so the server honours it as theirs. */
export const PERSON_CLICK = { [PERSON_CLICK_HEADER]: "1" } as const;

/** What a request carries that a person's click or an agent's call can send: the mark of the click only for the click. */
export const clickOf = (byPerson: boolean) => (byPerson ? PERSON_CLICK : {});

/** The list as the server answers it; a grant, change or revoke is followed by reading it again. */
interface DelegationsResponse {
  readonly delegations: readonly Delegation[];
}

/** Every delegation the person granted, revoked ones included. */
export const useDelegations = () => useQuery({ queryKey: QUERY_KEYS.delegations, queryFn: ({ signal }) => getJson<DelegationsResponse>(DELEGATION_PATHS.delegations, signal) });

/** Each of these is the person's own click; nothing an agent calls reaches them. */
export const grantDelegation = (change: DelegationChange) => sendJson<unknown>(DELEGATION_PATHS.delegations, "POST", change, undefined, PERSON_CLICK);

export const changeDelegation = (id: string, change: DelegationChange) => sendJson<unknown>(DELEGATION_PATHS.delegation(id), "PATCH", change, undefined, PERSON_CLICK);

/** Revokes at once; the delegation stays listed, revoked. */
export const revokeDelegation = (id: string) => sendJson<unknown>(DELEGATION_PATHS.delegation(id), "DELETE", undefined, undefined, PERSON_CLICK);

export const refreshDelegations = (queryClient: QueryClient): void => {
  void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.delegations });
};

/** What the delegations decide for one agent's call now. */
export const askAuthority = (request: AuthorityRequest) => sendJson<AuthorityAnswer>(DELEGATION_PATHS.authority, "POST", request);

/** The places a request in the person's words may mean, best first. */
export const findDestinations = (request: string) => getJson<FindResponse>(`${DELEGATION_PATHS.find}?${new URLSearchParams({ q: request }).toString()}`);
