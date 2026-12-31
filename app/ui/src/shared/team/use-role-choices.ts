import type { Assignment, PlanAgent, PlanRoles } from "@contracts/plans";
import { SEAT_ROLES } from "@contracts/plans";
import { MODEL_ROLES } from "@contracts/settings";
import { useModelChoices } from "@shared/agents/use-agents";
import { choiceOfSeat } from "@shared/agents/seat-choice";
import { useWorkers } from "@shared/agents/use-workers";
import type { ListAgents } from "./context";
import { reviewersNamed } from "./lines";
import { seatOfAgent } from "./use-words";

/** Every line of a list that names an agent. */
const namedIn = (plan: ListAgents): readonly (Assignment | null)[] => {
  const ofRoles = ({ builder, review, fallback }: PlanRoles) => [builder, ...reviewersNamed(review), ...fallback];
  return [
    plan.team.coordinator,
    ...(plan.team.builders?.seats ?? []).map(({ seat }) => seat),
    ...ofRoles(plan.roles),
    ...plan.items.flatMap((item) => [...ofRoles(item), ...(item.competition?.candidates ?? []), ...(item.competition?.judge.agents ?? [])]),
  ];
};

/** The agents and models each role of a list can be given, those a start can use, and the seats a project's default can name. */
export const useRoleChoices = (projectId: string, plan: ListAgents | undefined, agents: readonly PlanAgent[] | undefined) => {
  const workers = useWorkers(projectId);
  // Every seat the list and the project's defaults already name: a model one of them uses stays in its picker.
  const keep = [
    ...(plan === undefined ? [] : namedIn(plan).map((said) => choiceOfSeat(said))),
    ...(agents ?? []).map((agent) => choiceOfSeat(seatOfAgent(agent))),
    ...Object.values(SEAT_ROLES).map((role) => choiceOfSeat(workers.data?.agents[role])),
  ];
  // Each role lists the models in its own order, and the project's where it has one. The agents the project added work items and review them.
  const added = (workers.data?.added ?? []).map((name) => ({ value: name, label: name }));
  const choices = [...useModelChoices({ connections: true, role: MODEL_ROLES.builder, projectId, keep }), ...added];
  const reviewChoices = [...useModelChoices({ connections: true, role: MODEL_ROLES.reviewer, projectId, keep }), ...added];
  const coordinatorChoices = useModelChoices({ connections: true, role: MODEL_ROLES.coordinator, projectId, keep });
  const roleChoices = { coordinator: coordinatorChoices, builder: choices, reviewer: reviewChoices } as const;
  /** A plan starts only on an agent that works unattended, on any of its connections. */
  const startChoices = useModelChoices({ connections: true, needs: "shift", role: MODEL_ROLES.coordinator, projectId });
  const defaultSeats = [...new Set([...choices, ...reviewChoices, ...coordinatorChoices].map((choice) => choice.value))];
  return { roleChoices, startChoices, defaultSeats };
};
