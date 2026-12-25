import { BRANCH_NAMED_BY, SHIFT_PLACES, SHIFT_STATES, SHIFT_WATCH, type ShiftDetail } from "@contracts/shifts";
import { NAMESPACES } from "@core/constants";
import { Group, Text } from "@mantine/core";
import { useFormat } from "@shared/format";
import { IconArchive, IconCalendarTime, IconEye, IconEyeOff, IconGavel, IconGitBranch } from "@tabler/icons-react";
import { useTranslation } from "react-i18next";
import { neverWorked, type ShiftPace } from "./shift-insights";

/** When the shift ran, its branch, its watchman and its decisions, in one line under its name. */
export const ShiftMeta = ({ shift, pace }: Readonly<{ shift: ShiftDetail; pace: ShiftPace }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const { t: tAgents } = useTranslation(NAMESPACES.agents);
  const format = useFormat();
  const host = (name: string) => tAgents(`hosts.${name}`, { defaultValue: name });
  const decisions = pace.decisionsParked;
  return (
    <Group gap="lg" c="dimmed">
      {pace.startAt !== null && pace.endAt !== null && !neverWorked(shift) && (
        <Group gap={6}>
          <IconCalendarTime size={14} />
          <Text size="sm">
            {shift.state === SHIFT_STATES.armed && shift.gone === undefined ? t("item.since", { time: format.dateTime(pace.startAt) }) : format.range(pace.startAt, pace.endAt)}
          </Text>
        </Group>
      )}
      {shift.place === SHIFT_PLACES.filed && (
        <Group gap={6} data-testid="archived">
          <IconArchive size={14} />
          <Text size="sm">{shift.filedOn === null ? t("archived") : t("filed", { date: format.calendarDate(shift.filedOn) })}</Text>
        </Group>
      )}
      {shift.branch !== undefined && (
        <Group gap={6} wrap="nowrap" miw={0} data-testid="shift-branch">
          <IconGitBranch size={14} style={{ flex: "none" }} />
          <Text size="sm" style={{ overflowWrap: "anywhere" }}>
            {t("meta.branch")} <bdi dir="ltr">{shift.branch.name}</bdi>
            {shift.branch.namedBy === BRANCH_NAMED_BY.default && ` · ${t("meta.branchDefault")}`}
          </Text>
        </Group>
      )}
      {shift.watchman !== undefined && (
        <Group gap={6} data-testid="shift-watchman">
          <IconEye size={14} />
          <Text size="sm">{t("meta.watchman", { agent: host(shift.watchman.host), minutes: shift.watchman.everyMinutes })}</Text>
        </Group>
      )}
      {shift.watch === SHIFT_WATCH.off && (
        <Group gap={6} data-testid="shift-watchman">
          <IconEyeOff size={14} />
          <Text size="sm">{t("meta.watchmanOff")}</Text>
        </Group>
      )}
      {decisions > 0 && (
        <Group gap={6}>
          <IconGavel size={14} />
          <Text size="sm">{t("meta.decisions", { answered: Math.min(pace.decisionsAnswered, decisions), count: decisions })}</Text>
        </Group>
      )}
    </Group>
  );
};
