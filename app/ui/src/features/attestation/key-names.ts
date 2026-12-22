import type { ActionPayload, RosterKey } from "@contracts/attestation";
import { NAMESPACES } from "@core/constants";
import { spokenId } from "@shared/agents/model-families";
import { useAgentTitle } from "@shared/agents/use-agents";
import { useSessions } from "@shared/chat/api";
import { useDelegations } from "@shared/delegation/api";
import { useRepresentativeName } from "@shared/delegation/OnBehalf";
import { useTranslation } from "react-i18next";

/** What the core puts before the session's id in the label of an agent's key. */
const AGENT_LABEL = "agent ";

/** A key as a person knows it: its device's name, or the conversation it was granted to while that is known. */
export const useKeyName = (): ((key: RosterKey) => string) => {
  const { t } = useTranslation(NAMESPACES.attestation);
  const sessions = useSessions().data?.sessions ?? [];
  return ({ keyId, kind, label }) => {
    if (kind === "device") return label === "" ? keyId : label;
    return sessions.find((session) => label === `${AGENT_LABEL}${session.id}`)?.title ?? t("keys.kinds.agent");
  };
};

/** The agent an action was signed through, and the delegation it acted under, by the names a person knows them by while they are known. */
export const useSignerNames = () => {
  const { t } = useTranslation(NAMESPACES.attestation);
  const titleOf = useAgentTitle();
  const sessions = useSessions().data?.sessions ?? [];
  const delegations = useDelegations().data?.delegations;
  const representativeName = useRepresentativeName();
  return {
    agent: ({ host, model, sessionId }: NonNullable<ActionPayload["agent"]>): string => {
      const who = { host: titleOf(host), sessionId: sessions.find((session) => session.id === sessionId)?.title ?? sessionId };
      return model === null ? t("action.agentNoModel", who) : t("action.agent", { ...who, model: spokenId(model) });
    },
    delegation: (id: string): string => {
      const delegation = delegations?.find((each) => each.id === id);
      return delegation === undefined ? t("action.delegation", { id }) : t("action.delegationTo", { name: representativeName(delegation.representative) });
    },
  };
};
