import type { ColumnInput } from "@adapttable/mantine";
import type { ShiftSummary } from "@contracts/shifts";
import { SHIFT_STATES } from "@contracts/shifts";
import { NAMESPACES } from "@core/constants";
import { Badge, Group, Progress, Stack, Text } from "@mantine/core";
import { InlineText } from "@shared/markdown/InlineText";
import { modelColourOf, modelNameOf } from "@shared/models/models";
import { OpenFindings, WaitingDecisions } from "@shared/projects/WaitingLines";
import { CardTitle } from "@shared/table/CardTitle";
import { useFormat } from "@shared/format";
import type { TFunction } from "i18next";
import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { isDoneUnrecorded, standingKey, STANDING_COLOURS, standingOf } from "@shared/shifts/standing";

type Words = TFunction<typeof NAMESPACES.shifts>;
type Format = ReturnType<typeof useFormat>;

const PERCENT = 100;

const tokensOf = (shift: ShiftSummary): number => shift.tokens.input + shift.tokens.output;
export const itemsOf = (shift: ShiftSummary): number => shift.open + shift.ticked + shift.stopped + shift.closed;
export const doneShare = (shift: ShiftSummary): number => (itemsOf(shift) === 0 ? 0 : shift.ticked / itemsOf(shift));

export const ShiftProgress = ({ shift }: Readonly<{ shift: ShiftSummary }>) => <Progress value={doneShare(shift) * PERCENT} color="teal" size="sm" radius="xl" />;

/** How a shift, or one of its agents, stands. */
export const StandingBadge = ({ shift }: Readonly<{ shift: ShiftSummary }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  return (
    <Badge variant="light" color={STANDING_COLOURS[standingOf(shift)]} style={{ flex: "none" }}>
      {t(standingKey(shift))}
    </Badge>
  );
};

/** The models that worked a shift, by name; nothing when none is on record. */
export const modelsText = (shift: ShiftSummary): string | null => [...new Set(shift.models.map((model) => modelNameOf(model.model) ?? ""))].filter((name) => name !== "").join(", ") || null;

/** The models that worked a shift, each by its name and in its colour. */
export const ShiftModels = ({ shift }: Readonly<{ shift: ShiftSummary }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const names = [...new Map(shift.models.map((model) => [modelNameOf(model.model) ?? "", model.model])).entries()];
  return (
    <Group gap={10}>
      {names.map(([name, model]) => (
        <Group key={name} gap={5} wrap="nowrap">
          <span style={{ width: 8, height: 8, borderRadius: "50%", background: modelColourOf(model) }} />
          <Text size="xs">{name === "" ? t("modelNotRecorded") : name}</Text>
        </Group>
      ))}
    </Group>
  );
};

const waitingOf = ({ waits }: ShiftSummary): number => (waits === undefined ? 0 : waits.decisions + waits.findings);

/** What of a shift waits for the person: its decisions, then its open findings; nothing while there are none. A press opens the shift, whose page has them. */
const ShiftWaiting = ({ shift: { waits } }: Readonly<{ shift: ShiftSummary }>) =>
  waits !== undefined && (
    <Stack gap={4} data-testid="shift-waits">
      <WaitingDecisions count={waits.decisions} />
      <OpenFindings count={waits.findings} />
    </Stack>
  );

/** When an agent last worked a shift nobody works now; a running one is at work, so its last moment says nothing. */
const lastActiveOf = (shift: ShiftSummary): string | undefined => (standingOf(shift) === SHIFT_STATES.armed ? undefined : shift.lastActiveAt);

/** When a shift started, and when it was last active once it no longer runs; nothing for one that never started. */
const ShiftDates = ({ shift }: Readonly<{ shift: ShiftSummary }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const format = useFormat();
  const lastActive = lastActiveOf(shift);
  const dates = [
    ...(shift.startedAt === undefined ? [] : [t("startedOn", { date: format.dateTime(shift.startedAt) })]),
    ...(lastActive === undefined ? [] : [t("lastActiveOn", { date: format.dateTime(lastActive) })]),
  ];
  if (dates.length === 0) return null;
  return (
    <Text size="xs" c="dimmed" data-testid="shift-dates">
      {dates.join(" · ")}
    </Text>
  );
};

/** One moment in a cell of a table; a dash when there is none. */
const MomentCell = ({ at }: Readonly<{ at: string | undefined }>) => useFormat().dateTime(at);

const STARTED_COLUMN = "started";
const LAST_ACTIVE_COLUMN = "lastActive";

/** The columns of a shift's dates, which a list sorts with the newest first. */
export const DATE_COLUMNS: readonly string[] = [STARTED_COLUMN, LAST_ACTIVE_COLUMN];

/** When each row's shift started and was last active; `shiftOf` finds the shift, null for a row that has none. */
export const dateColumns = <TRow,>(t: Words, shiftOf: (row: TRow) => ShiftSummary | null): ColumnInput<TRow>[] => [
  { key: STARTED_COLUMN, header: t("columns.started"), sortable: true, sortValue: (row) => shiftOf(row)?.startedAt ?? null, accessor: (row) => <MomentCell at={shiftOf(row)?.startedAt} /> },
  {
    key: LAST_ACTIVE_COLUMN,
    header: t("columns.lastActive"),
    sortable: true,
    sortValue: (row) => shiftOf(row)?.lastActiveAt ?? null,
    accessor: (row) => {
      const shift = shiftOf(row);
      return <MomentCell at={shift === null ? undefined : lastActiveOf(shift)} />;
    },
  },
];

/** The columns every list of shifts has, around the ones of its own. */
export const shiftColumns = (t: Words, format: Format, own: ColumnInput<ShiftSummary>): ColumnInput<ShiftSummary>[] => [
  { key: "title", header: t("columns.title"), sortable: true, sortValue: (shift) => shift.title, accessor: (shift) => <InlineText text={shift.title} /> },
  own,
  {
    key: "ticked",
    header: t("columns.items"),
    sortable: true,
    sortValue: doneShare,
    accessor: (shift) => (
      <Stack gap={4} miw={110}>
        <Text size="xs">{t("itemCount", { ticked: shift.ticked, total: itemsOf(shift) })}</Text>
        <ShiftProgress shift={shift} />
      </Stack>
    ),
  },
  { key: "waiting", header: t("columns.waiting"), sortable: true, sortValue: waitingOf, accessor: (shift) => <ShiftWaiting shift={shift} /> },
  ...dateColumns<ShiftSummary>(t, (shift) => shift),
  { key: "working", header: t("columns.working"), sortable: true, sortValue: (shift) => shift.time.workingSeconds, accessor: (shift) => format.duration(shift.time.workingSeconds) },
  { key: "tokens", header: t("columns.tokens"), sortable: true, sortValue: tokensOf, accessor: (shift) => (tokensOf(shift) === 0 ? "—" : format.compact(tokensOf(shift))) },
  { key: "models", header: t("columns.models"), sortable: true, sortValue: modelsText, accessor: (shift) => <ShiftModels shift={shift} /> },
];

/** One shift's card: its name and standing, its items done, what `children` says of it now, what waits for the person, when it started and was last active, its time and tokens, and the models that worked it. `pick` sits beside its standing, for a list that chooses shifts. */
export const ShiftCard = ({ shift, children, pick, actions }: Readonly<{ shift: ShiftSummary; children: ReactNode; pick?: ReactNode; /** What can be done with it, under everything it says. */ actions?: ReactNode }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const format = useFormat();
  return (
    <Stack gap="xs" data-testid="shift-card" data-shift={shift.id}>
      <Group justify="space-between" wrap="nowrap" align="flex-start">
        <CardTitle fw={600} lineClamp={2}>
          <InlineText text={shift.title} />
        </CardTitle>
        <Group gap={8} wrap="nowrap" style={{ flex: "none" }}>
          <StandingBadge shift={shift} />
          {pick}
        </Group>
      </Group>
      <ShiftProgress shift={shift} />
      <Text size="xs" c="dimmed">{t("itemCount", { ticked: shift.ticked, total: itemsOf(shift) })}</Text>
      {children}
      <ShiftWaiting shift={shift} />
      <ShiftDates shift={shift} />
      {!isDoneUnrecorded(shift) && (
        <Text size="xs" c="dimmed">
          {/* A shift that worked and counted no tokens kept no usage record; it did not work for free. */}
          {tokensOf(shift) === 0 && shift.time.workingSeconds > 0
            ? t("timeNoTokens", { time: format.duration(shift.time.workingSeconds) })
            : t("timeAndTokens", { time: format.duration(shift.time.workingSeconds), tokens: format.compact(tokensOf(shift)) })}
        </Text>
      )}
      <ShiftModels shift={shift} />
      {actions}
    </Stack>
  );
};
