import type { RosterKey, VerifiedAction } from "@contracts/attestation";

/** The record each action targets, with every action on it, in the order verification listed them. */
export interface RecordActions {
  readonly target: string;
  readonly actions: readonly VerifiedAction[];
}

/** Actions grouped under each record they target; an action on several records shows under each. */
export const byRecord = (actions: readonly VerifiedAction[]): readonly RecordActions[] => {
  const groups = new Map<string, VerifiedAction[]>();
  for (const action of actions) {
    for (const target of action.payload.targets) {
      const group = groups.get(target);
      if (group === undefined) groups.set(target, [action]);
      else group.push(action);
    }
  }
  return [...groups].map(([target, list]) => ({ target, actions: list }));
};

/**
 * Whether a typed fingerprint is the roster's. Only spaces and line breaks a person adds while
 * reading it out are ignored; case and every other character count, as they do in the digest.
 */
export const sameFingerprint = (roster: string, typed: string): boolean => {
  const bare = (value: string) => value.replace(/\s+/g, "");
  return bare(typed) !== "" && bare(roster) === bare(typed);
};

/** A key that still signs: not revoked. Only these can be rotated, revoked or trusted. */
export const isLive = (key: RosterKey): boolean => key.revokedAt === null;

