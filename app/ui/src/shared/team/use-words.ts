import type { AssignmentProblem, PlanAgent, Seat } from "@contracts/plans";
import { ASSIGNMENT_ORIGINS, PLAN_PLACES } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { useAgentTitle } from "@shared/agents/use-agents";
import { useSeatName } from "@shared/agents/use-seat-name";
import { useTranslation } from "react-i18next";
import type { LineRef } from "./lines";

/** The seat an agent works on in the end; null when it is the Coordinator's to choose. */
export const seatOfAgent = ({ host, connection, model, effort }: PlanAgent): Seat | null =>
  host === null ? null : { host: host.value, ...(connection === null ? {} : { connection: connection.value }), ...(model === null ? {} : { model: model.value }), ...(effort === null ? {} : { effort: effort.value }) };

/** What a person reads about an agent of a plan: its role, where its model comes from, and what stands in its way. */
export const useAgentWords = (projectId: string) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const nameOf = useSeatName(projectId);
  const titleOf = useAgentTitle();
  return {
    nameOf,
    /** The role of a line's agent, with its number where several share it. A first Reviewer has one only as one of `several`. */
    role: (ref: LineRef, several = false): string => {
      if (ref.place === PLAN_PLACES.reviewer && (several || ref.entry > 1)) return t("agents.places.oneReviewer", { number: ref.entry });
      if (ref.place === PLAN_PLACES.anyBuilder || ref.place === PLAN_PLACES.candidate || ref.place === PLAN_PLACES.judge || ref.place === PLAN_PLACES.fallback) return t(`agents.places.${ref.place}`, { number: ref.entry });
      return t(`agents.places.${ref.place}`);
    },
    /** What an agent runs on when its own line does not say, and who says so. */
    inherited: (agent: PlanAgent | undefined): string => {
      const seat = agent === undefined ? null : seatOfAgent(agent);
      if (agent === undefined || seat === null) return t(agent?.place === PLAN_PLACES.coordinator ? "agents.startersChoice" : "agents.coordinatorsChoice");
      const from = agent.model?.from === ASSIGNMENT_ORIGINS.character ? ASSIGNMENT_ORIGINS.character : agent.host?.from;
      if (from === ASSIGNMENT_ORIGINS.coordinator) return t("agents.from.coordinator", { agent: nameOf(seat) });
      if (from === ASSIGNMENT_ORIGINS.character) return t("agents.from.character", { agent: nameOf(seat) });
      if (from === ASSIGNMENT_ORIGINS.builder) return t("agents.from.builder", { agent: nameOf(seat) });
      // What a shift runs on now is no line of its list.
      if (from === ASSIGNMENT_ORIGINS.command) return nameOf(seat);
      return from === ASSIGNMENT_ORIGINS.project ? t("agents.from.project", { agent: nameOf(seat) }) : t("fromPlan", { seat: nameOf(seat) });
    },
    problem: (problem: AssignmentProblem): string => {
      if ("host" in problem) return t(`agents.problems.${problem.kind}`, { agent: titleOf(problem.host) });
      if ("skill" in problem) return t(`agents.problems.${problem.kind}`, { skill: problem.skill.key, source: problem.skill.source });
      return t(`agents.problems.${problem.kind}`, { character: problem.character.name });
    },
  };
};
