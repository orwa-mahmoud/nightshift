import type { ShiftHistory, ShiftPause } from "@contracts/shifts";
import { NAMESPACES } from "@core/constants";
import { SECOND_MS } from "@core/time";
import { Group, Stack, Text } from "@mantine/core";
import { useFormat } from "@shared/format";
import { Section } from "@shared/ui/Section";
import { useTranslation } from "react-i18next";

const secondsOf = ({ from, to }: ShiftPause): number | null => (to === null ? null : (Date.parse(to) - Date.parse(from)) / SECOND_MS);

/** Every pause of a shift in order, each with how long it was, why, and what the owner said; nothing for a shift that was never paused. */
export const PauseHistory = ({ history }: Readonly<{ history: ShiftHistory | undefined }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const format = useFormat();
  if (history === undefined || history.pauses.length === 0) return null;
  return (
    <Section title={t("pauses.title")}>
      <Stack gap="sm" data-testid="pause-history">
        {history.elapsedSeconds !== null && (
          <Text size="sm">{t("pauses.elapsed", { elapsed: format.duration(history.elapsedSeconds), paused: format.duration(history.pausedSeconds) })}</Text>
        )}
        <Stack component="ol" gap="sm" m={0} p={0} style={{ listStyle: "none" }}>
          {history.pauses.map((pause) => (
            <Stack component="li" key={pause.from} gap={2} data-testid="pause" data-why={pause.why}>
              <Group gap="xs" justify="space-between">
                <Text size="sm" fw={500}>
                  {pause.to === null ? t("pauses.ongoing", { when: format.dateTime(pause.from) }) : format.range(pause.from, pause.to)}
                </Text>
                {pause.to !== null && (
                  <Text size="xs" c="dimmed">
                    {format.duration(secondsOf(pause))}
                  </Text>
                )}
              </Group>
              <Text size="sm" c="dimmed" style={{ overflowWrap: "anywhere" }}>
                {t(`pause.why.${pause.why}`)} {pause.said !== null && <bdi>“{pause.said}”</bdi>}
              </Text>
            </Stack>
          ))}
        </Stack>
      </Stack>
    </Section>
  );
};
