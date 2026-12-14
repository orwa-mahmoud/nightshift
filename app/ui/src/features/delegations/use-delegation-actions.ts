import type { Delegation } from "@contracts/delegation";
import { ACTION_KINDS, NO_ARGUMENTS } from "@contracts/catalog";
import { useAction } from "@shared/catalog/context";
import { delegationChangeArgument, delegationFieldsSchema } from "./requests";
import type { DelegationChanges } from "./DelegationsPage";
import { enumOf, requiredTextArgument } from "@shared/catalog/arguments";

/**
 * The delegations' actions. Grant, change and revoke run only from the person's own click; an
 * agent sees them and is refused, so a representative never widens its own authority.
 */
export const useDelegationActions = (delegations: readonly Delegation[] | undefined, changes: DelegationChanges): void => {
  const known = delegations !== undefined;
  const live = (delegations ?? []).filter((delegation) => delegation.revokedAt === null).map((delegation) => delegation.id);
  const idOf = { type: "string", enum: enumOf(live), description: "The delegation's id." } as const;

  useAction(
    () => ({
      descriptor: {
        key: "delegation.list",
        kind: ACTION_KINDS.read,
        description: "List every delegation the person granted, revoked ones included: who it is for, what it covers, its level and when it ends.",
        arguments: NO_ARGUMENTS,
      },
      isAvailable: () => known,
      run: () => ({ delegations }),
    }),
    [known, delegations],
  );

  useAction(
    () => ({
      descriptor: {
        key: "delegation.grant",
        kind: ACTION_KINDS.write,
        description: "Grant a representative authority: which projects, actions, sessions and decisions, at which level, until when. Only the person's own click grants; an agent's call is refused.",
        arguments: NO_ARGUMENTS,
        jsonSchema: { type: "object", properties: delegationFieldsSchema, required: ["level"], additionalProperties: false },
      },
      personOnly: true,
      isAvailable: () => known,
      run: (args) => changes.grant(delegationChangeArgument(args)),
    }),
    [known],
  );

  useAction(
    () => ({
      descriptor: {
        key: "delegation.change",
        kind: ACTION_KINDS.write,
        description: "Change a delegation: only the fields named change. Only the person's own click changes one.",
        arguments: NO_ARGUMENTS,
        jsonSchema: { type: "object", properties: { id: idOf, ...delegationFieldsSchema }, required: ["id"], additionalProperties: false },
      },
      personOnly: true,
      isAvailable: () => live.length > 0,
      run: (args) => changes.change(requiredTextArgument(args, "id"), delegationChangeArgument(args)),
    }),
    [live.join("|")],
  );

  useAction(
    () => ({
      descriptor: {
        key: "delegation.revoke",
        kind: ACTION_KINDS.destructive,
        description: "Revoke a delegation at once; it stays listed as revoked and grants nothing, even to an action already queued. Only the person's own click revokes.",
        arguments: { type: "object", properties: { id: idOf }, required: ["id"], additionalProperties: false },
      },
      personOnly: true,
      isAvailable: () => live.length > 0,
      run: (args) => changes.revoke(requiredTextArgument(args, "id")),
    }),
    [live.join("|")],
  );
};
