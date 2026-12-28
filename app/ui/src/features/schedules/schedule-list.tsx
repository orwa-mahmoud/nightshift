import type { ListColumns } from "@shared/table/list-columns";
import type { ScheduleSummary } from "@contracts/schedules";
import { NAMESPACES } from "@core/constants";
import { Group, Stack, Text } from "@mantine/core";
import { useFormat } from "@shared/format";
import { CardTitle } from "@shared/table/CardTitle";
import { IconCalendarRepeat, IconClock, IconFolder } from "@tabler/icons-react";
import type { ColumnInput } from "@adapttable/mantine";
import { useTranslation } from "react-i18next";
import { listedWhenText } from "./when";
import { type Format, kindText, nextDueText, SCHEDULE_STATES, ScheduleState, scheduleStateOf, type SchedulesT } from "./schedule-words";

/** One schedule as a card: its name and state, where it runs, how often, and when it runs next. */
export const ScheduleCard = ({ schedule, where }: Readonly<{ schedule: ScheduleSummary; where: string }>) => {
  const { t } = useTranslation(NAMESPACES.schedules);
  const format = useFormat();
  return (
    <Stack gap="xs" data-testid="schedule-card">
      <Group justify="space-between" wrap="nowrap" align="flex-start">
        <CardTitle fw={600} lineClamp={2}>
          {schedule.name}
        </CardTitle>
        <ScheduleState schedule={schedule} />
      </Group>
      <Group gap={6} c="dimmed" wrap="nowrap">
        <IconFolder size={14} style={{ flex: "none" }} />
        <Text size="sm" truncate>
          {where}
        </Text>
      </Group>
      <Group gap={6} c="dimmed" wrap="nowrap">
        <IconCalendarRepeat size={14} style={{ flex: "none" }} />
        <Text size="xs">
          {listedWhenText(t, format, schedule)} · {kindText(t, schedule)}
        </Text>
      </Group>
      <Group gap={6} c="dimmed" wrap="nowrap">
        <IconClock size={14} style={{ flex: "none" }} />
        <Text size="xs">{nextDueText(t, format, schedule)}</Text>
      </Group>
    </Stack>
  );
};

/** The columns of the schedules table. */
export const scheduleColumnsOf = (t: SchedulesT, format: Format, shared: ListColumns, projectName: (schedule: ScheduleSummary) => string): ColumnInput<ScheduleSummary>[] => [
  { key: "name", header: shared.name, sortable: true },
  { key: "where", header: t("columns.where"), sortable: true, sortValue: projectName, accessor: projectName },
  { key: "kind", header: t("columns.kind"), sortable: true, sortValue: (schedule) => kindText(t, schedule), accessor: (schedule) => kindText(t, schedule) },
  { key: "cadence", header: t("columns.repeats"), sortable: true, sortValue: (schedule) => listedWhenText(t, format, schedule), accessor: (schedule) => listedWhenText(t, format, schedule) },
  { key: "nextDue", header: t("columns.next"), sortable: true, sortValue: (schedule) => schedule.nextDue ?? null, accessor: (schedule) => nextDueText(t, format, schedule) },
  {
    key: "state",
    header: t("columns.state"),
    sortable: true,
    sortValue: scheduleStateOf,
    filter: { type: "select", external: true, options: SCHEDULE_STATES.map((state) => ({ value: state, label: t(`state.${state}`) })), getValue: scheduleStateOf },
    accessor: (schedule) => <ScheduleState schedule={schedule} />,
  },
  shared.created({ at: (schedule) => schedule.created }),
  shared.updated({ at: (schedule) => schedule.updated }),
];
