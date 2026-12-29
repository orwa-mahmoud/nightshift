import type { HeldProfile } from "@contracts/plans";
import { HeldParts } from "@shared/profiles/HeldParts";
import { useFailureText } from "@shared/api/failure";
import { useChangeHeldProfile } from "./api";

/** What the plan copied from its profile, each part of it open to change until the plan runs. */
export const PlanProfile = ({ projectId, planKey, held }: Readonly<{ projectId: string; planKey: string; held: HeldProfile }>) => {
  const change = useChangeHeldProfile(projectId, planKey);
  const wordsOf = useFailureText();
  const save = (facts: Readonly<Record<string, string>>) => { change.mutate({ facts: Object.entries(facts).map(([name, value]) => ({ name, value })) }); };
  return <HeldParts projectId={projectId} held={held} of="plan" change={{ busy: change.isPending, problem: change.error === null ? null : wordsOf(change.error), onSave: save }} />;
};
