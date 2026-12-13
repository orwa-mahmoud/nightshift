import type { ActionDispute } from "@contracts/attestation";
import { requiredText } from "@shared/characters/requests";

// What an attestation call carries, read loudly: a wrong shape says which argument and why.

/** The one action a call names, which must be one verification listed. */
export const actionIdArgument = (args: Readonly<Record<string, unknown>>, known: readonly string[]): string => {
  const actionId = requiredText(args, "actionId");
  if (!known.includes(actionId)) throw new Error(`actionId ${actionId} is not an action this project records`);
  return actionId;
};

/** A dispute from a call: the action it disputes and why. */
export const disputeArgument = (args: Readonly<Record<string, unknown>>, known: readonly string[]): ActionDispute => ({
  actionId: actionIdArgument(args, known),
  reason: requiredText(args, "reason").trim(),
});
