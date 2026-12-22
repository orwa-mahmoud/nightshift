import { ALLOWED_BY, type AllowedBy } from "@contracts/catalog";
import type { OnBehalf } from "@contracts/delegation";
import { REQUESTER } from "@contracts/delegation";
import { NAMESPACES } from "@core/constants";
import { Group, Stack, Text } from "@mantine/core";
import { useTranslation } from "react-i18next";
import { spokenId } from "../agents/model-families";
import { useAgentTitle } from "../agents/use-agents";
import { useDelegations } from "./api";
import { useCharacterName } from "./use-names";

/** A representative's name: its character's, or the assistant with none. */
export const useRepresentativeName = (): ((representative: string | null) => string) => {
  const { t } = useTranslation(NAMESPACES.delegation);
  const characterName = useCharacterName();
  return (representative) => (representative === null ? t("who.noCharacter") : characterName(representative));
};

const Line = ({ label, value, part }: Readonly<{ label: string; value: string; part: string }>) => (
  <Group gap={6} wrap="nowrap" data-part={part}>
    <Text size="xs" c="dimmed">
      {label}
    </Text>
    <Text size="xs" fw={500} truncate dir="auto">
      {value}
    </Text>
  </Group>
);

/** Who stood behind one call, each apart: the person who asked, the representative that acted, and the agent that ran it. */
export const OnBehalfLines = ({ onBehalf, allowedBy }: Readonly<{ onBehalf: OnBehalf; allowedBy?: AllowedBy | undefined }>) => {
  const { t } = useTranslation(NAMESPACES.delegation);
  const { t: tApproval } = useTranslation(NAMESPACES.approval);
  const delegations = useDelegations().data?.delegations;
  /** A delegation for one conversation is the person's yes to it; another is one they set up. */
  const allower = (): string | null => {
    if (onBehalf.delegation !== null && allowedBy !== ALLOWED_BY.person) return tApproval(delegations?.find((one) => one.id === onBehalf.delegation)?.conversation == null ? "by.delegation" : "by.conversation");
    return allowedBy === undefined ? null : tApproval(`by.${allowedBy}`);
  };
  const allowed = allower();
  const nameOf = useRepresentativeName();
  const titleOf = useAgentTitle();
  const requester = onBehalf.requester === REQUESTER ? t("who.you") : onBehalf.requester;
  if (onBehalf.agent === null) {
    return (
      <Stack gap={0} data-testid="on-behalf">
        <Line part="requester" label={t("who.requester")} value={requester} />
        <Line part="agent" label={t("who.agent")} value={t("who.byHand")} />
      </Stack>
    );
  }
  const agent = [titleOf(onBehalf.agent.host), ...(onBehalf.agent.model === null ? [] : [spokenId(onBehalf.agent.model)])].join(" · ");
  return (
    <Stack gap={0} data-testid="on-behalf">
      <Line part="requester" label={t("who.requester")} value={requester} />
      <Line part="representative" label={t("who.representative")} value={nameOf(onBehalf.representative)} />
      <Line part="agent" label={t("who.agent")} value={agent} />
      {allowed !== null && <Line part="delegation" label={tApproval("by.label")} value={allowed} />}
    </Stack>
  );
};
