import type { ListColumns } from "@shared/table/list-columns";
import type { ColumnInput } from "@adapttable/mantine";
import { lineCell } from "@shared/table/cells";
import type { ShiftSummary } from "@contracts/shifts";
import { SHIFT_STATES } from "@contracts/shifts";
import { NAMESPACES } from "@core/constants";
import { Badge, Box, Group, Progress, Stack, Text } from "@mantine/core";
import { InlineText } from "@shared/markdown/InlineText";
import { modelColourOf, modelNameOf } from "@shared/models/models";
import { OpenFindings, WaitingDecisions } from "@shared/projects/WaitingLines";
import { CardTitle } from "@shared/table/CardTitle";
import { useFormat } from "@shared/format";
import { useNow } from "@shared/hooks/use-now";
import { MINUTE_MS } from "@core/time";
import type { TFunction } from "i18next";
import { Fragment, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { tokensOf } from "./receipt-tokens";
import { tookOf } from "./shift-insights";
import { isDoneUnrecorded, standingKey, STANDING_COLOURS, standingOf } from "@shared/shifts/standing";

type Words = TFunction<typeof NAMESPACES.shifts>;
type Format = ReturnType<typeof useFormat>;

const PERCENT = 100;

const spentBy = (shift: ShiftSummary): number => (shift.work ?? []).reduce((sum, { unsplitTokens }) => sum + unsplitTokens, tokensOf(shift.tokens) ?? 0);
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

/** When a shift started and was last active, how long that took without its pauses, up to now while it runs, and what its agents worked in all and their tokens: each on a row of its own, the names in one column and the values in the next. */
const ShiftTimes = ({ shift }: Readonly<{ shift: ShiftSummary }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const { t: tCommon } = useTranslation();
  const format = useFormat();
  const { startedAt } = shift;
  const worked = shift.time.workingSeconds;
  const runs = standingOf(shift) === SHIFT_STATES.armed;
  const now = useNow(runs && startedAt !== undefined, MINUTE_MS);
  const lastActive = lastActiveOf(shift);
  const took = tookOf(shift, now);
  const facts: { readonly name: string; readonly value: string }[] = [];
  if (startedAt !== undefined) facts.push({ name: tCommon("columns.created"), value: format.shortDateTime(startedAt) });
  if (lastActive !== undefined) facts.push({ name: tCommon("columns.updated"), value: format.shortDateTime(lastActive) });
  // Paused for a time no record says, it has no duration to show.
  const unsaid = shift.stoodStillSeconds === null;
  if (took !== null || unsaid) facts.push({ name: t("duration"), value: unsaid ? t("hero.noTime") : format.duration(took) });
  if (!isDoneUnrecorded(shift)) {
    // A shift that worked and counted no tokens kept no usage record; it did not work for free.
    const unrecorded = spentBy(shift) === 0 && worked > 0;
    facts.push({ name: t("agentsWorked"), value: format.duration(worked) }, { name: t("columns.tokens"), value: unrecorded ? t("hero.noTime") : format.compact(spentBy(shift)) });
  }
  return facts.length === 0 ? null : (
    <Box component="dl" m={0} fz="xs" style={{ display: "grid", gridTemplateColumns: "fit-content(45%) 1fr", columnGap: "var(--mantine-spacing-sm)", rowGap: 4 }} data-testid="shift-times">
      {facts.map(({ name, value }) => (
        <Fragment key={name}>
          <Text component="dt" inherit c="dimmed">{name}</Text>
          <Text component="dd" inherit m={0}>{value}</Text>
        </Fragment>
      ))}
    </Box>
  );
};

/** When each row's shift started, which is when it came to be, and was last active; `shiftOf` finds the shift, null for a row that has none. */
export const dateColumns = <TRow,>(shared: ListColumns, shiftOf: (row: TRow) => ShiftSummary | null): ColumnInput<TRow>[] => [
  shared.created({ at: (row) => shiftOf(row)?.startedAt }),
  shared.updated({ at: (row) => shiftOf(row)?.lastActiveAt }),
];

/** The columns every list of shifts has, around the ones of its own. */
export const shiftColumns = (t: Words, format: Format, shared: ListColumns, own: ColumnInput<ShiftSummary>): ColumnInput<ShiftSummary>[] => [
  { key: "title", header: shared.name, sortable: true, sortValue: (shift) => shift.title, accessor: (shift) => <InlineText text={shift.title} /> },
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
  ...dateColumns<ShiftSummary>(shared, (shift) => shift),
  { key: "working", align: "end", header: t("columns.working"), sortable: true, sortValue: (shift) => shift.time.workingSeconds, accessor: lineCell((shift) => format.duration(shift.time.workingSeconds)) },
  { key: "tokens", align: "end", header: t("columns.tokens"), sortable: true, sortValue: spentBy, accessor: (shift) => (spentBy(shift) === 0 ? "—" : format.compact(spentBy(shift))) },
  { key: "models", header: t("columns.models"), sortable: true, sortValue: modelsText, accessor: (shift) => <ShiftModels shift={shift} /> },
];

/** One shift's card: its name and standing, its items done, what `children` says of it now, what waits for the person, from when to when it ran and how long that took, what its agents worked in all and their tokens, and the models that worked it. `pick` sits beside its standing, for a list that chooses shifts. */
export const ShiftCard = ({ shift, children, pick, menu, actions }: Readonly<{ shift: ShiftSummary; children: ReactNode; pick?: ReactNode; /** What else can be done with it, at its top corner. */ menu?: ReactNode; /** What can be done with it, under everything it says. */ actions?: ReactNode }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  return (
    <Stack gap="xs" data-testid="shift-card" data-shift={shift.id}>
      <Group justify="space-between" wrap="nowrap" align="flex-start">
        <CardTitle fw={600}>
          <InlineText text={shift.title} />
        </CardTitle>
        <Group gap={8} wrap="nowrap" style={{ flex: "none" }}>
          <StandingBadge shift={shift} />
          {pick}
          {menu}
        </Group>
      </Group>
      <ShiftProgress shift={shift} />
      <Text size="xs" c="dimmed">{t("itemCount", { ticked: shift.ticked, total: itemsOf(shift) })}</Text>
      {children}
      <ShiftWaiting shift={shift} />
      <ShiftTimes shift={shift} />
      <ShiftModels shift={shift} />
      {actions}
    </Stack>
  );
};
