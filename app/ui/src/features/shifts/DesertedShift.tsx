import type { ShiftDetail } from "@contracts/shifts";
import { AGENT_ROLES, SHIFT_WATCH } from "@contracts/shifts";
import { NAMESPACES } from "@core/constants";
import { Stack, Text } from "@mantine/core";
import { Section } from "@shared/ui/Section";
import { useTranslation } from "react-i18next";
import { isUnended, standingKey } from "@shared/shifts/standing";

/** A shift that should run and whose Coordinator is gone: what happened, and how it goes on. Nothing for any other shift, nor for an agent's page. */
export const DesertedShift = ({ shift }: Readonly<{ shift: ShiftDetail }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  if (shift.gone === undefined || shift.role !== AGENT_ROLES.coordinator) return null;
  const goesOn = shift.watch === SHIFT_WATCH.watched ? "goneCard.next" : "goneCard.unwatched";
  return (
    <Section title={t(standingKey(shift))}>
      <Stack gap="xs" data-testid="deserted-shift">
        <Text size="sm">{t("goneCard.why")}</Text>
        <Text size="sm" c="dimmed">
          {t(isUnended(shift) ? "goneCard.closed" : goesOn)}
        </Text>
      </Stack>
    </Section>
  );
};
