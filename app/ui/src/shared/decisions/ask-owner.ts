import type { Decision, DecisionResponse } from "@contracts/plans";
import { PLAN_PATHS } from "@contracts/plans";
import type { ProjectSummary } from "@contracts/projects";
import { shiftsQuery } from "@shared/records/api";
import { skipToken, useQueries, useQuery } from "@tanstack/react-query";
import { useMemo } from "react";
import { sendJson } from "../api/client";
import { fillPath } from "../api/paths";
import { PERSON_CLICK } from "../delegation/api";
import { useProjectNames } from "../project-names";
import { useProjects } from "../projects/use-projects";
import type { ProjectDecision } from "./answer";
import { decisionsQuery } from "./use-open-decisions";

/** The answers a live card gives: the default as it stands, a refusal, or an answer in words. */
export type CardAnswer = "approve" | "reject" | "answer";

/**
 * Answers a decision once. `submission` names this press of the button, so the same press sent
 * again after a lost acknowledgement changes nothing, and another window's answer to a decision
 * already answered is refused.
 */
export const answerOnce = (projectId: string, decisionId: string, answer: CardAnswer, note: string, submission: string, plan = "", draft = false) =>
  sendJson<DecisionResponse>(fillPath(PLAN_PATHS.decision, { projectId, decisionId }), "POST", {
    answer,
    submission,
    ...(note === "" ? {} : { note }),
    ...(answer === "reject" && plan !== "" ? { plan } : {}),
    ...(answer === "reject" && draft ? { draft: true } : {}),
  }, undefined, PERSON_CLICK);

/** Gives a decision the project it belongs to, by what `names` calls it. */
export const inProject = (project: ProjectSummary, names: ReadonlyMap<string, string>) => (decision: Decision): ProjectDecision =>
  ({ ...decision, projectId: project.id, projectName: names.get(project.id) ?? project.name });

/** Every decision of every project that a shift put on the owner's screen, each with its project. */
export const useCardDecisions = (): readonly ProjectDecision[] => {
  const projects = useProjects();
  const names = useProjectNames();
  const listed = useMemo(() => projects.data?.projects ?? [], [projects.data]);
  const decisions = useQueries({
    queries: listed.map((project) => decisionsQuery(project.id)),
    combine: (results) => results.map((result) => result.data),
  });
  return useMemo(
    () =>
      listed.flatMap((project, index) =>
        (decisions[index]?.decisions ?? [])
          .filter((decision: Decision) => decision.ask !== null && !decision.notice && !decision.archived)
          .map(inProject(project, names)),
      ),
    [listed, names, decisions],
  );
};

/** A project's shifts, for a choice of one. */
export const useProjectShifts = (projectId: string | null) =>
  useQuery({ ...shiftsQuery(projectId ?? ""), ...(projectId === null ? { queryFn: skipToken } : {}) });
