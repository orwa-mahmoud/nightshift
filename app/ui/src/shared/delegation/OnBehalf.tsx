import type { OnBehalf } from "@contracts/delegation";
import { REQUESTER } from "@contracts/delegation";
import { NAMESPACES } from "@core/constants";
import { Group, Stack, Text } from "@mantine/core";
import { useTranslation } from "react-i18next";
import { useCharacterLookup } from "../characters/characters";

/** A representative's name: its character's, or the assistant with none. */
export const useRepresentativeName = (): ((representative: string | null) => string) => {
  const { t } = useTranslation(NAMESPACES.delegation);
  const lookup = useCharacterLookup();
  return (representative) => (representative === null ? t("who.noCharacter") : (lookup(representative)?.name ?? representative));
};

const Line = ({ label, value, part }: Readonly<{ label: string; value: string; part: string }>) => (
  <Group gap={6} wrap="nowrap" data-part={part}>
    <Text size="xs" c="dimmed">
      {label}
    </Text>
    <Text size="xs" fw={500} truncate>
      {value}
    </Text>
  </Group>
);

/** Who stood behind one call, each apart: the person who asked, the representative that acted, and the agent that ran it. */
export const OnBehalfLines = ({ onBehalf }: Readonly<{ onBehalf: OnBehalf }>) => {
  const { t } = useTranslation(NAMESPACES.delegation);
  const nameOf = useRepresentativeName();
  const requester = onBehalf.requester === REQUESTER ? t("who.you") : onBehalf.requester;
  if (onBehalf.agent === null) {
    return (
      <Stack gap={0} data-testid="on-behalf">
        <Line part="requester" label={t("who.requester")} value={requester} />
        <Line part="agent" label={t("who.agent")} value={t("who.byHand")} />
      </Stack>
    );
  }
  const agent = onBehalf.agent.model === null ? onBehalf.agent.host : `${onBehalf.agent.host} · ${onBehalf.agent.model}`;
  return (
    <Stack gap={0} data-testid="on-behalf">
      <Line part="requester" label={t("who.requester")} value={requester} />
      <Line part="representative" label={t("who.representative")} value={nameOf(onBehalf.representative)} />
      <Line part="agent" label={t("who.agent")} value={agent} />
      {onBehalf.delegation !== null && <Line part="delegation" label={t("who.delegation")} value={onBehalf.delegation} />}
    </Stack>
  );
};
