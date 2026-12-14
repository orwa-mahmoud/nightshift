import type { ActionDispute } from "@contracts/attestation";
import { requiredTextArgument } from "@shared/catalog/arguments";

// What an attestation call carries, read loudly: a wrong shape says which argument and why.

/** The one action a call names, which must be one verification listed. */
export const actionIdArgument = (args: Readonly<Record<string, unknown>>, known: readonly string[]): string => {
  const actionId = requiredTextArgument(args, "actionId");
  if (!known.includes(actionId)) throw new Error(`actionId ${actionId} is not an action this project records`);
  return actionId;
};

/** A dispute from a call: the action it disputes and why. */
export const disputeArgument = (args: Readonly<Record<string, unknown>>, known: readonly string[]): ActionDispute => ({
  actionId: actionIdArgument(args, known),
  reason: requiredTextArgument(args, "reason").trim(),
});
