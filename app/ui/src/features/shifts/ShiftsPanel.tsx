import type { ShiftState, ShiftSummary } from "@contracts/shifts";
import { AGENT_ROLES, SHIFT_STATES } from "@contracts/shifts";
import { ACTION_KINDS } from "@contracts/catalog";
import { NAMESPACES } from "@core/constants";
import { Badge, Group, Progress, Stack, Text } from "@mantine/core";
import { modelColourOf, modelNameOf } from "@shared/models/models";
import { CatalogTable } from "@shared/table/CatalogTable";
import { CardTitle } from "@shared/table/CardTitle";
import type { ColumnInput } from "@adapttable/mantine";
import type { TFunction } from "i18next";
import { useCallback, useMemo } from "react";
import { fillPath } from "@shared/api/paths";
import { useAction } from "@shared/catalog/context";
import { useFormat } from "@shared/format";
import { QueryState } from "@shared/ui/QueryState";
import { StateView } from "@shared/ui/StateView";
import { useTranslation } from "react-i18next";
import { useNavigate } from "react-router";
import { useShifts } from "./api";
import { SHIFTS_PAGE_PATHS } from "./paths";
import { newestFirst, withAgents } from "./shift-insights";
import { InlineText } from "@shared/markdown/InlineText";
import { enumOf, projectIdField } from "@shared/catalog/arguments";

export const SHIFT_STATE_COLORS: Readonly<Record<ShiftState, string>> = {
  [SHIFT_STATES.armed]: "teal",
  [SHIFT_STATES.stopped]: "orange",
  [SHIFT_STATES.ended]: "gray",
  [SHIFT_STATES.notArmed]: "gray",
};

const PERCENT = 100;

const tokensOf = (shift: ShiftSummary): number => shift.tokens.input + shift.tokens.output;

const itemsOf = (shift: ShiftSummary): number => shift.open + shift.ticked + shift.stopped;
const doneShare = (shift: ShiftSummary): number => (itemsOf(shift) === 0 ? 0 : shift.ticked / itemsOf(shift));

const ShiftProgress = ({ shift }: Readonly<{ shift: ShiftSummary }>) => <Progress value={doneShare(shift) * PERCENT} color="teal" size="sm" radius="xl" />;

/** The day a shift was filed, or that it is live or waits to be filed. */
const whenText = (t: TFunction<typeof NAMESPACES.runs>, format: ReturnType<typeof useFormat>, shift: ShiftSummary): string => {
  if (shift.filedOn !== null) return format.calendarDate(shift.filedOn);
  return shift.state === SHIFT_STATES.ended ? t("notFiled") : t("liveNow");
};

/** The models that worked a shift, each by its name and in its colour. */
const ShiftModels = ({ shift }: Readonly<{ shift: ShiftSummary }>) => {
  const { t } = useTranslation(NAMESPACES.runs);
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

/** The shifts table's columns. */
const shiftsColumnsOf = (t: TFunction<typeof NAMESPACES.runs>, format: ReturnType<typeof useFormat>): ColumnInput<ShiftSummary>[] => [
  { key: "title", header: t("columns.title"), sortable: true, sortValue: (shift) => shift.title, accessor: (shift) => <InlineText text={shift.title} /> },
  {
    key: "state",
    header: t("columns.state"),
    sortable: true,
    filter: { type: "select", external: true, options: Object.values(SHIFT_STATES).map((state) => ({ value: state, label: t(`state.${state}`) })) },
    accessor: (shift) => (
      <Badge variant="light" color={SHIFT_STATE_COLORS[shift.state]}>
        {t(`state.${shift.state}`)}
      </Badge>
    ),
  },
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
  { key: "when", header: t("columns.when"), sortable: true, sortValue: (shift) => shift.filedOn ?? "9999", accessor: (shift) => whenText(t, format, shift) },
  { key: "working", header: t("columns.working"), sortable: true, sortValue: (shift) => shift.time.workingSeconds, accessor: (shift) => format.duration(shift.time.workingSeconds) },
  { key: "tokens", header: t("columns.tokens"), sortable: true, sortValue: tokensOf, accessor: (shift) => (tokensOf(shift) === 0 ? "—" : format.compact(tokensOf(shift))) },
  { key: "models", header: t("columns.models"), accessor: (shift) => <ShiftModels shift={shift} /> },
];

/** One shift's card: its name and state, its items done, its time and tokens, and the models that worked it. */
const ShiftCard = ({ shift }: Readonly<{ shift: ShiftSummary }>) => {
  const { t } = useTranslation(NAMESPACES.runs);
  const format = useFormat();
  return (
    <Stack gap="xs" data-testid="shift-card">
      <Group justify="space-between" wrap="nowrap" align="flex-start">
        <CardTitle fw={600} lineClamp={2}>
          <InlineText text={shift.title} />
        </CardTitle>
        <Badge variant="light" color={SHIFT_STATE_COLORS[shift.state]} style={{ flex: "none" }}>
          {t(`state.${shift.state}`)}
        </Badge>
      </Group>
      <ShiftProgress shift={shift} />
      <Group justify="space-between" c="dimmed" gap="xs">
        <Text size="xs">{t("itemCount", { ticked: shift.ticked, total: itemsOf(shift) })}</Text>
        <Text size="xs">{whenText(t, format, shift)}</Text>
      </Group>
      <Text size="xs" c="dimmed">
        {/* A shift that worked and counted no tokens kept no usage record; it did not work for free. */}
        {tokensOf(shift) === 0 && shift.time.workingSeconds > 0
          ? t("timeNoTokens", { time: format.duration(shift.time.workingSeconds) })
          : t("timeAndTokens", { time: format.duration(shift.time.workingSeconds), tokens: format.compact(tokensOf(shift)) })}
      </Text>
      <ShiftModels shift={shift} />
    </Stack>
  );
};

/** A project's shifts, live and filed, with each shift's state, progress, time and tokens. */
export const ShiftsPanel = ({ projectId }: Readonly<{ projectId: string }>) => {
  const { t } = useTranslation(NAMESPACES.runs);
  const read = useShifts(projectId);
  const navigate = useNavigate();
  const format = useFormat();
  const shiftsColumns = useMemo(() => shiftsColumnsOf(t, format), [t, format]);
  const openShift = useCallback((shift: ShiftSummary) => void navigate(fillPath(SHIFTS_PAGE_PATHS.shift, { projectId, shiftId: shift.id })), [navigate, projectId]);
  const shiftCard = useCallback((shift: ShiftSummary) => <ShiftCard shift={shift} />, []);
  const all = read.data?.shifts ?? [];
  /** A agent or reviewer works one item of a shift, and shows on that shift's page, not as a shift of its own. */
  const shifts = newestFirst(all.filter((shift) => shift.role === AGENT_ROLES.coordinator).map((shift) => withAgents(shift, all)));
  const ids = all.map((shift) => shift.id);

  useAction(
    () => ({
      descriptor: {
        key: "shift.open",
        kind: ACTION_KINDS.navigate,
        description: "Open one of the project's shifts: its items, receipts, snags and shift log.",
        projectArgument: "projectId",
        arguments: {
          type: "object",
          properties: {
            projectId: projectIdField(),
            shiftId: { type: "string", enum: enumOf(ids), description: "The shift to open." },
          },
          required: ["projectId", "shiftId"],
          additionalProperties: false,
        },
      },
      isAvailable: () => ids.length > 0,
      run: async (args) => navigate(fillPath(SHIFTS_PAGE_PATHS.shift, { projectId: String(args.projectId), shiftId: String(args.shiftId) })),
    }),
    [ids.join("|"), navigate],
  );

  return (
    <QueryState isPending={read.isPending} error={read.error} hasData={read.data !== undefined} onRetry={() => void read.refetch()}>
      {shifts.length === 0 ? (
        <StateView state={{ kind: "empty", message: t("empty") }} />
      ) : (
        <CatalogTable<ShiftSummary>
          tableId={`shifts-${projectId}`}
          label={t("table")}
          rows={shifts}
          rowKey={(shift) => shift.id}
          onRowClick={openShift}
          columns={shiftsColumns}
          card={shiftCard}
        />
      )}
    </QueryState>
  );
};
