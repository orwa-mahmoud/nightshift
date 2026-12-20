import type { Assignment } from "@contracts/plans";
import { NO_CHARACTER } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { useTranslation } from "react-i18next";
import { useSeatName } from "./use-seat-name";

/** A line's agent in one phrase: its agent and model, and who it acts as. */
export const useAssignmentName = (projectId?: string): ((said: Assignment) => string) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const nameOf = useSeatName(projectId);
  return (said) => {
    if (said.unread !== undefined) return said.unread.words;
    const agent = said.host === undefined ? null : nameOf({ ...said, host: said.host });
    if (said.character === undefined) return agent ?? t("inherit");
    if (said.character === NO_CHARACTER) return agent === null ? t("agents.noCharacter") : `${agent} · ${t("agents.noCharacter")}`;
    return agent === null ? said.character.name : t("agents.as", { agent, character: said.character.name });
  };
};
