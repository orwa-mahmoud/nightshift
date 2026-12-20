import type { AskOwnerChange, AskOwnerSettings, Decision, DecisionResponse } from "@contracts/plans";
import { ASK_OWNER_SHIFT, PLAN_PATHS } from "@contracts/plans";
import type { ShiftsResponse } from "@contracts/shifts";
import { SHIFT_PATHS } from "@contracts/shifts";
import { QUERY_KEYS } from "@core/constants";
import { skipToken, useMutation, useQueries, useQuery, useQueryClient } from "@tanstack/react-query";
import { useMemo } from "react";
import { getJson, sendJson } from "../api/client";
import { fillPath } from "../api/paths";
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
export const answerOnce = (projectId: string, decisionId: string, answer: CardAnswer, note: string, submission: string) =>
  sendJson<DecisionResponse>(fillPath(PLAN_PATHS.decision, { projectId, decisionId }), "POST", {
    answer,
    submission,
    ...(note === "" ? {} : { note }),
  });

/** Every decision of every project that a shift put on the owner's screen, each with its project. */
export const useCardDecisions = (): readonly ProjectDecision[] => {
  const projects = useProjects();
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
          .map((decision) => ({ ...decision, projectId: project.id, projectName: project.name })),
      ),
    [listed, decisions],
  );
};

const askOwnerPath = (projectId: string, shiftId: string | null): string => {
  const path = fillPath(PLAN_PATHS.askOwner, { projectId });
  return shiftId === null ? path : `${path}?${ASK_OWNER_SHIFT}=${encodeURIComponent(shiftId)}`;
};

/** How the owner is asked about a parked decision, for a project, or for one shift when `shiftId` names it. */
export const useAskOwner = (projectId: string, shiftId: string | null = null) =>
  useQuery({
    queryKey: QUERY_KEYS.askOwner(projectId, shiftId),
    queryFn: ({ signal }) => getJson<AskOwnerSettings>(askOwnerPath(projectId, shiftId), signal),
    enabled: projectId !== "",
  });

/** Changes how the owner is asked, for a project or for one shift. */
export const useSetAskOwner = (projectId: string, shiftId: string | null = null) => {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (change: AskOwnerChange) => sendJson<AskOwnerSettings>(askOwnerPath(projectId, shiftId), "POST", change),
    onSuccess: () => queryClient.invalidateQueries({ queryKey: QUERY_KEYS.askOwnerOf(projectId) }),
  });
};

/** A project's shifts, for the settings each one keeps for itself. */
export const useProjectShifts = (projectId: string | null) =>
  useQuery({
    queryKey: QUERY_KEYS.shifts(projectId ?? ""),
    queryFn: projectId === null ? skipToken : ({ signal }) => getJson<ShiftsResponse>(fillPath(SHIFT_PATHS.shifts, { projectId }), signal),
  });
