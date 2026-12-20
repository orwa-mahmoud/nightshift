import type { ShiftDetail, ShiftSummary } from "@contracts/shifts";
import { NAMESPACES } from "@core/constants";
import { shiftQuery } from "@shared/records/api";
import { useQuery } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";
import { useWorkerName } from "./floor/FloorGlance";

/** Who an agent is in its shift, by its role and its item's number such as "Reviewer of item 3", and that shift once it is read. */
export const useAgentPlace = (projectId: string, agent: Pick<ShiftSummary, "role" | "number" | "parentId" | "itemId">): { readonly who: string; readonly shift: ShiftDetail | undefined } => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const workerName = useWorkerName();
  const shift = useQuery({ ...shiftQuery(projectId, agent.parentId ?? ""), enabled: agent.parentId !== null }).data;
  const number = shift?.items.find((item) => item.id === agent.itemId)?.number;
  const who = workerName(agent);
  return { who: number === undefined ? who : t("agentPage.of", { who, number }), shift };
};
