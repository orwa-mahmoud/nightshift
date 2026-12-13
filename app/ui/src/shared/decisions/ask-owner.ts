import type { AskOwnerChange, AskOwnerSettings, Decision, DecisionResponse, DecisionsResponse } from "@contracts/plans";
import { ASK_OWNER_RUN, PLAN_PATHS } from "@contracts/plans";
import type { RunsResponse } from "@contracts/runs";
import { RUN_PATHS } from "@contracts/runs";
import { QUERY_KEYS } from "@core/constants";
import { useMutation, useQueries, useQuery, useQueryClient } from "@tanstack/react-query";
import { useMemo } from "react";
import { getJson, sendJson } from "../api/client";
import { fillPath } from "../api/paths";
import { useProjects } from "../projects/use-projects";
import type { ProjectDecision } from "./answer";

/** The answers a live card gives: the default as it stands, a refusal, or an answer in words. */
export type CardAnswer = "approve" | "reject" | "answer";

/**
 * Answers a decision once. `submission` names this press of the button, so the same press sent
 * again after a lost acknowledgement changes nothing, and another window's answer to a decision
 * already answered is refused.
 */
export const answerOnce = (projectId: string, decisionId: string, answer: CardAnswer, note: string, submission: string) =>
  sendJson<DecisionResponse>(fillPath(PLAN_PATHS.decision, { projectId, decisionId }), "POST", {
    answer,
    submission,
    ...(note === "" ? {} : { note }),
  });

/** Every decision of every project that a run put on the owner's screen, each with its project. */
export const useCardDecisions = (): readonly ProjectDecision[] => {
  const projects = useProjects();
  const listed = useMemo(() => projects.data?.projects ?? [], [projects.data]);
  const decisions = useQueries({
    queries: listed.map((project) => ({
      queryKey: QUERY_KEYS.decisions(project.id),
      queryFn: () => getJson<DecisionsResponse>(fillPath(PLAN_PATHS.decisions, { projectId: project.id })),
    })),
    combine: (results) => results.map((result) => result.data),
  });
  return useMemo(
    () =>
      listed.flatMap((project, index) =>
        (decisions[index]?.decisions ?? [])
          .filter((decision: Decision) => decision.ask !== null && !decision.notice && !decision.archived)
          .map((decision) => ({ ...decision, projectId: project.id, projectName: project.name })),
      ),
    [listed, decisions],
  );
};

const askOwnerPath = (projectId: string, runId: string | null): string => {
  const path = fillPath(PLAN_PATHS.askOwner, { projectId });
  return runId === null ? path : `${path}?${ASK_OWNER_RUN}=${encodeURIComponent(runId)}`;
};

/** How the owner is asked about a parked decision, for a project, or for one run when `runId` names it. */
export const useAskOwner = (projectId: string, runId: string | null = null) =>
  useQuery({
    queryKey: QUERY_KEYS.askOwner(projectId, runId),
    queryFn: () => getJson<AskOwnerSettings>(askOwnerPath(projectId, runId)),
    enabled: projectId !== "",
  });

/** Changes how the owner is asked, for a project or for one run. */
export const useSetAskOwner = (projectId: string, runId: string | null = null) => {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (change: AskOwnerChange) => sendJson<AskOwnerSettings>(askOwnerPath(projectId, runId), "POST", change),
    onSuccess: () => queryClient.invalidateQueries({ queryKey: QUERY_KEYS.askOwnerOf(projectId) }),
  });
};

/** A project's runs, for the settings each one keeps for itself. */
export const useProjectRuns = (projectId: string) =>
  useQuery({
    queryKey: QUERY_KEYS.runs(projectId),
    queryFn: () => getJson<RunsResponse>(fillPath(RUN_PATHS.runs, { projectId })),
    enabled: projectId !== "",
  });
