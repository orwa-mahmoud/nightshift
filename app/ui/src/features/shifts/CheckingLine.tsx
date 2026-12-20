import type { ShiftChecking } from "@contracts/shifts";
import { CHECK_TIMES } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { Badge, Group, Text } from "@mantine/core";
import { useFormat } from "@shared/format";
import { useShiftLines } from "@shared/records/shift-lines";
import { useTranslation } from "react-i18next";

/** When the shift's checks run, when they last did, and whether they are due or how far off they are. */
export const CheckingLine = ({ checking, live }: Readonly<{ checking: ShiftChecking; live: boolean }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const format = useFormat();
  const lines = useShiftLines();
  const { checks, lastRanAt, itemsSince, due } = checking;
  const left = checks.kind === CHECK_TIMES.items ? Math.max(0, (checks.count ?? 0) - itemsSince) : 0;
  return (
    <Group gap="xs" data-testid="shift-checking">
      <Text size="sm">{lines.checks(checks)}</Text>
      {checks.kind !== CHECK_TIMES.never && (
        <Text size="sm" c="dimmed">
          {lastRanAt === null ? t("checks.notYet") : t("checks.lastRan", { when: format.dateTime(lastRanAt) })}
        </Text>
      )}
      {live && due && <Badge color="orange" variant="light">{t("checks.due")}</Badge>}
      {live && !due && left > 0 && (
        <Text size="sm" c="dimmed">
          {t("checks.left", { number: left })}
        </Text>
      )}
    </Group>
  );
};
