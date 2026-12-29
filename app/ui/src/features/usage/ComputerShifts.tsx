import { isoOf } from "@core/time";
import { useListColumns } from "@shared/table/list-columns";
import type { ColumnInput } from "@adapttable/mantine";
import type { ComputerFigures, ProjectComputerUse, ShiftComputerUse } from "@contracts/computer-use";
import { SHIFT_STATES } from "@contracts/shifts";
import { NAMESPACES } from "@core/constants";
import { Badge, Group, Stack, Text } from "@mantine/core";
import { Figure, Figures } from "@shared/computer-use/Figure";
import { useFigureWords } from "@shared/computer-use/figure-words";
import { figureOf, type Measure, MEASURES, NO_FIGURE, RECORDING_SETTING } from "@shared/computer-use/figures";
import { RecordingOff } from "@shared/computer-use/RecordingOff";
import { useFormat } from "@shared/format";
import { InlineText } from "@shared/markdown/InlineText";
import { projectSettingPath, shiftComputerPath } from "@shared/project-tabs";
import { CardTitle } from "@shared/table/CardTitle";
import { CatalogTable } from "@shared/table/CatalogTable";
import { IconLine, LINE_ICON } from "@shared/ui/IconLine";
import { Section } from "@shared/ui/Section";
import { StateView } from "@shared/ui/StateView";
import { IconCalendarOff, IconInfoCircle } from "@tabler/icons-react";
import { useCallback, useMemo } from "react";
import { useTranslation } from "react-i18next";
import { useNavigate } from "react-router";

/** When a shift's last figures were taken, in the active language. */
const useLastMeasured = () => {
  const format = useFormat();
  return ({ lastAt }: ShiftComputerUse): string => format.dateTime(lastAt === null ? null : isoOf(lastAt));
};

/** Marks a shift that is running. */
const RunningBadge = () => {
  const { t } = useTranslation(NAMESPACES.shifts);
  return (
    <Badge variant="light" color="teal" style={{ flex: "none" }}>
      {t(`state.${SHIFT_STATES.armed}`)}
    </Badge>
  );
};

/** What a running shift uses now, in the table; empty for any other. */
const NowCell = ({ now, limits }: Readonly<Pick<ShiftComputerUse, "now" | "limits">>) => {
  const { line } = useFigureWords();
  if (now === null) return null;
  return (
    <Stack gap={4} align="flex-start">
      <RunningBadge />
      <Text size="xs">{line(now, { memoryAtMost: limits.memoryAtMost })}</Text>
    </Stack>
  );
};

/** One of a shift's highest figures, in the table; one that could not be read says so, where the shift has others. */
const HighestCell = ({ highest, limits, measure }: Readonly<Pick<ShiftComputerUse, "highest" | "limits"> & { measure: Measure }>) => {
  const { say, noteOf } = useFigureWords();
  const figure = figureOf(highest, measure);
  const note = figure === null ? null : noteOf(measure, limits);
  return (
    <Stack gap={0} align="flex-end">
      <Text size="sm" style={{ whiteSpace: "nowrap" }} {...(figure === null ? { c: "dimmed" } : {})}>
        {highest === null ? NO_FIGURE : say(measure, figure)}
      </Text>
      {note !== null && (
        <Text size="xs" c="dimmed" ta="end">
          {note}
        </Text>
      )}
    </Stack>
  );
};

/** A shift's highest figures, and what it uses now while it runs or when it was last measured. */
const CardFigures = ({ shift, highest }: Readonly<{ shift: ShiftComputerUse; highest: ComputerFigures }>) => {
  const { t } = useTranslation(NAMESPACES.usage);
  const { name, say, noteOf, line } = useFigureWords();
  const lastMeasured = useLastMeasured();
  const now = shift.now === null ? "" : line(shift.now, { memoryAtMost: shift.limits.memoryAtMost });
  return (
    <>
      <Figures>
        {MEASURES.map((measure) => {
          const figure = figureOf(highest, measure);
          return <Figure key={measure} label={name(measure)} words={say(measure, figure)} unread={figure === null} note={figure === null ? null : noteOf(measure, shift.limits)} />;
        })}
      </Figures>
      <Text size="xs" {...(now === "" ? { c: "dimmed" } : {})}>
        {now === "" ? t("computer.lastAt", { when: lastMeasured(shift) }) : t("computer.now", { figures: now })}
      </Text>
    </>
  );
};

/** One shift's card: its name and its figures, or that it has none, as a shift that has only just begun. */
const ShiftUseCard = ({ shift }: Readonly<{ shift: ShiftComputerUse }>) => {
  const { t } = useTranslation(NAMESPACES.usage);
  return (
    <Stack gap="xs" data-testid="computer-shift" data-shift={shift.shiftId}>
      <Group justify="space-between" wrap="nowrap" align="flex-start">
        <CardTitle fw={600}>
          <InlineText text={shift.title} />
        </CardTitle>
        {shift.now !== null && <RunningBadge />}
      </Group>
      {shift.highest === null ? (
        <Text size="xs" c="dimmed">
          {t("computer.none")}
        </Text>
      ) : (
        <CardFigures shift={shift} highest={shift.highest} />
      )}
    </Stack>
  );
};

const shiftCard = (shift: ShiftComputerUse) => <ShiftUseCard shift={shift} />;

const titleCell = (shift: ShiftComputerUse) => <InlineText text={shift.title} />;
const nowCell = (shift: ShiftComputerUse) => <NowCell now={shift.now} limits={shift.limits} />;
const highestCell = (measure: Measure) => (shift: ShiftComputerUse) => <HighestCell highest={shift.highest} limits={shift.limits} measure={measure} />;

/** The project's shifts, the newest first: each at its highest, and leading to what it used over its whole run. */
const ShiftList = ({ projectId, shifts }: Readonly<{ projectId: string; shifts: readonly ShiftComputerUse[] }>) => {
  const { t } = useTranslation(NAMESPACES.usage);
  const { name } = useFigureWords();
  const { name: heading } = useListColumns();
  const lastMeasured = useLastMeasured();
  const navigate = useNavigate();
  const columns = useMemo<ColumnInput<ShiftComputerUse>[]>(
    () => [
      { key: "title", header: heading, sortable: true, sortValue: (shift) => shift.title, accessor: titleCell },
      { key: "now", header: t("computer.nowColumn"), sortable: true, sortValue: ({ now }) => now?.memory, accessor: nowCell },
      ...MEASURES.map((measure) => ({
        key: measure,
        header: name(measure),
        sortable: true,
        sortValue: (shift: ShiftComputerUse) => figureOf(shift.highest, measure),
        align: "end" as const,
        accessor: highestCell(measure),
      })),
      { key: "last", header: t("computer.last"), sortable: true, sortValue: (shift) => shift.lastAt, accessor: lastMeasured },
    ],
    [t, name, heading, lastMeasured],
  );
  const open = useCallback((shift: ShiftComputerUse) => void navigate(shiftComputerPath(projectId, shift.shiftId)), [navigate, projectId]);
  return (
    <CatalogTable<ShiftComputerUse>
      tableId={`computer-use-${projectId}`}
      label={t("computer.list")}
      title={t("computer.highest")}
      rows={shifts}
      rowKey={(shift) => shift.shiftId}
      onRowClick={open}
      columns={columns}
      card={shiftCard}
      highestFirst={MEASURES}
    />
  );
};

/** How many shifts have no figures and since when they are recorded, and what a figure marked as the most of it means. */
const Missing = ({ use }: Readonly<{ use: ProjectComputerUse }>) => {
  const { t } = useTranslation(NAMESPACES.usage);
  const format = useFormat();
  const hasAtMost = use.shifts.some(({ limits }) => limits.memoryAtMost);
  const since = use.unrecorded > 0 ? use.since : null;
  if (since === null && !hasAtMost) return null;
  return (
    <Section>
      <Stack gap={6}>
        {since !== null && (
          <IconLine icon={<IconCalendarOff size={LINE_ICON} style={{ flex: "none", marginTop: 3 }} />} wraps>
            {t("computer.unrecorded", { count: use.unrecorded, when: format.day(isoOf(since)) })}
          </IconLine>
        )}
        {hasAtMost && (
          <IconLine icon={<IconInfoCircle size={LINE_ICON} style={{ flex: "none", marginTop: 3 }} />} wraps>
            {t("computer.atMostMeans")}
          </IconLine>
        )}
      </Stack>
    </Section>
  );
};

/** Why no shift is listed: the recording is off, those there were ran without it, or there was none. */
const emptyWords = ({ recording, unrecorded }: ProjectComputerUse) => {
  if (!recording) return "computer.off";
  return unrecorded === 0 ? "computer.nothing" : "computer.allUnrecorded";
};

/** What each of the project's shifts used of the computer; in its place, why there is nothing yet, with the way to the setting when the recording is off. */
export const ComputerShifts = ({ projectId, use }: Readonly<{ projectId: string; use: ProjectComputerUse }>) => {
  const { t } = useTranslation(NAMESPACES.usage);
  const { t: tCommon } = useTranslation();
  const navigate = useNavigate();
  const settingPath = projectSettingPath(projectId, RECORDING_SETTING);
  if (use.shifts.length === 0) {
    const action = { label: tCommon("computer.openSetting"), onClick: () => void navigate(settingPath) };
    return <StateView state={{ kind: "empty", message: t(emptyWords(use), { count: use.unrecorded }), ...(use.recording ? {} : { action }) }} />;
  }
  return (
    <Stack gap="sm">
      {!use.recording && <RecordingOff words={t("computer.off")} to={settingPath} />}
      <Missing use={use} />
      <ShiftList projectId={projectId} shifts={use.shifts} />
    </Stack>
  );
};
