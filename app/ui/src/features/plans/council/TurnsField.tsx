import type { CouncilParticipant, CouncilSettingsChange } from "@contracts/council";
import { NAMESPACES } from "@core/constants";
import { ActionIcon, Button, Group, Stack, Text } from "@mantine/core";
import { moved } from "@shared/agents/model-choices";
import { useFormat } from "@shared/format";
import { IconArrowDown, IconArrowUp } from "@tabler/icons-react";
import { useTranslation } from "react-i18next";
import { inTurnOrder } from "./requests";

/** The order the participants speak in, moved one place at a time. */
export const TurnsField = ({ participants, turns, onChange }: Readonly<{ participants: readonly CouncilParticipant[]; turns: readonly string[]; onChange: (change: CouncilSettingsChange) => void }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const format = useFormat();
  const ordered = inTurnOrder(participants, turns);
  return (
    <Stack gap={4} data-testid="council-turns">
      <Group justify="space-between" align="flex-start" wrap="nowrap">
        <Stack gap={0} style={{ flex: 1 }}>
          <Text size="sm" fw={500}>
            {t("council.settings.turns")}
          </Text>
          <Text size="xs" c="dimmed">
            {t("council.settings.turnsHint")}
          </Text>
        </Stack>
        <Button size="compact-xs" variant="subtle" disabled={turns.length === 0} onClick={() => { onChange({ turns: [] }); }}>
          {t("council.settings.ownOrder")}
        </Button>
      </Group>
      {ordered.map((participant, index) => (
        <Group key={participant.id} gap="xs" wrap="nowrap" data-testid="council-turn">
          <Text size="sm" style={{ flex: 1 }}>
            {format.number(index + 1)}. <bdi>{participant.label}</bdi>
          </Text>
          <ActionIcon
            size="sm"
            variant="subtle"
            aria-label={t("council.settings.earlier", { label: participant.label })}
            disabled={index === 0}
            onClick={() => { onChange({ turns: moved(ordered.map((entry) => entry.id), participant.id, index - 1) }); }}
          >
            <IconArrowUp size={14} />
          </ActionIcon>
          <ActionIcon
            size="sm"
            variant="subtle"
            aria-label={t("council.settings.later", { label: participant.label })}
            disabled={index === ordered.length - 1}
            onClick={() => { onChange({ turns: moved(ordered.map((entry) => entry.id), participant.id, index + 1) }); }}
          >
            <IconArrowDown size={14} />
          </ActionIcon>
        </Group>
      ))}
    </Stack>
  );
};
