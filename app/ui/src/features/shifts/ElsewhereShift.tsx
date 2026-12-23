import type { ShiftDetail } from "@contracts/shifts";
import { NAMESPACES } from "@core/constants";
import { Stack, Text } from "@mantine/core";
import { standingKey } from "@shared/shifts/standing";
import { Section } from "@shared/ui/Section";
import { useTranslation } from "react-i18next";

/** A shift another clone of the project started: who started it, and what a person can do instead of going on with it. Nothing for any other shift. */
export const ElsewhereShift = ({ shift }: Readonly<{ shift: ShiftDetail }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  if (shift.elsewhere === undefined) return null;
  const { by } = shift.elsewhere;
  return (
    <Section title={t(standingKey(shift))}>
      <Stack gap="xs" data-testid="elsewhere-shift">
        <Text size="sm">{by === null ? t("elsewhereCard.unnamed") : t("elsewhereCard.by", { who: by })}</Text>
        {shift.open > 0 && (
          <Text size="sm" c="dimmed">
            {t("elsewhereCard.instead")}
          </Text>
        )}
      </Stack>
    </Section>
  );
};
