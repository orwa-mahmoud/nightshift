import type { ShiftSummary } from "@contracts/shifts";
import { AGENT_ROLES, SHIFT_PLACES, SHIFT_STATES } from "@contracts/shifts";
import { ACTION_KINDS } from "@contracts/catalog";
import type { ColumnInput } from "@adapttable/mantine";
import { NAMESPACES } from "@core/constants";
import { Anchor, Badge, Group, Stack, Text } from "@mantine/core";
import { CatalogTable } from "@shared/table/CatalogTable";
import type { TFunction } from "i18next";
import { useCallback, useMemo } from "react";
import { fillPath } from "@shared/api/paths";
import { useAction } from "@shared/catalog/context";
import { useFormat } from "@shared/format";
import { projectTabPath } from "@shared/project-tabs";
import { QueryState } from "@shared/ui/QueryState";
import { StateView } from "@shared/ui/StateView";
import { useTranslation } from "react-i18next";
import { Link, useNavigate } from "react-router";
import { AgentsAtWork } from "./AgentsAtWork";
import { useShifts, useTimelines } from "./api";
import { type AtWork, atWork } from "./at-work";
import { SHIFTS_PAGE_PATHS } from "./paths";
import { PauseLine } from "./PausedShift";
import { byStanding, withAgents } from "./shift-insights";
import { ShiftCard, shiftColumns } from "./shift-list";
import { isPaused, standingKey, STANDING_COLOURS, standingOf } from "./standing";
import { enumOf, projectIdField } from "@shared/catalog/arguments";

const NO_ITEMS: ReadonlyMap<string, AtWork> = new Map();

/** What a shift that is not filed does now: who works on it, why it is paused, or that it is finished and waits to be filed. */
const NowLine = ({ shift, work }: Readonly<{ shift: ShiftSummary; work: AtWork | undefined }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  if (isPaused(shift)) return <PauseLine pause={shift.pause} />;
  if (shift.state === SHIFT_STATES.armed) return work === undefined ? null : <AgentsAtWork work={work} />;
  if (shift.state !== SHIFT_STATES.ended) return null;
  return <Text size="xs" c="dimmed">{t("notFiled")}</Text>;
};

/** A shift's standing, with what it is doing now under it. */
const StandingCell = ({ shift, work }: Readonly<{ shift: ShiftSummary; work: AtWork | undefined }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  return (
    <Stack gap={4}>
      <Group><Badge variant="light" color={STANDING_COLOURS[standingOf(shift)]}>{t(standingKey(shift))}</Badge></Group>
      <NowLine shift={shift} work={work} />
    </Stack>
  );
};

/** The column of a shift's standing, which the agents at work in `works` fill in. */
const standingColumn = (t: TFunction<typeof NAMESPACES.shifts>, works: ReadonlyMap<string, AtWork>): ColumnInput<ShiftSummary> => ({
  key: "state",
  header: t("columns.standing"),
  sortable: true,
  filter: { type: "select", external: true, options: Object.values(SHIFT_STATES).map((state) => ({ value: state, label: t(`state.${state}`) })) },
  accessor: (shift) => <StandingCell shift={shift} work={works.get(shift.id)} />,
});

/** A project's shifts that are not filed: the ones at work, paused or finished, each with its progress, time and tokens. */
export const ShiftsPanel = ({ projectId }: Readonly<{ projectId: string }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const read = useShifts(projectId);
  const navigate = useNavigate();
  const format = useFormat();
  const all = read.data?.shifts ?? [];
  /** An agent works one item of a shift, and shows on that shift's page, not as a shift of its own. */
  const whole = all.filter((shift) => shift.role === AGENT_ROLES.coordinator);
  const shifts = byStanding(whole.filter((shift) => shift.place === SHIFT_PLACES.live).map((shift) => withAgents(shift, all)));
  const running = shifts.filter((shift) => shift.state === SHIFT_STATES.armed);
  const timelines = useTimelines(projectId, running.map((shift) => shift.id));
  // The agents are counted from what happened, which needs no item's own words.
  const works = useMemo(() => (timelines.length === 0 ? NO_ITEMS : new Map(timelines.map((timeline) => [timeline.shiftId, atWork(read.data?.shifts.find((shift) => shift.id === timeline.shiftId) ?? { state: SHIFT_STATES.notArmed }, [], timeline)]))), [timelines, read.data]);
  const columns = useMemo(() => shiftColumns(t, format, standingColumn(t, works)), [t, format, works]);
  const openShift = useCallback((shift: ShiftSummary) => void navigate(fillPath(SHIFTS_PAGE_PATHS.shift, { projectId, shiftId: shift.id })), [navigate, projectId]);
  const shiftCard = useCallback((shift: ShiftSummary) => <ShiftCard shift={shift}><NowLine shift={shift} work={works.get(shift.id)} /></ShiftCard>, [works]);
  const ids = all.map((shift) => shift.id);

  useAction(
    () => ({
      descriptor: {
        key: "shift.open",
        kind: ACTION_KINDS.navigate,
        description: "Open one of the project's shifts, filed ones included: its items, receipts, snags and shift log.",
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
        <Stack gap="xs" align="center">
          <StateView state={{ kind: "empty", message: whole.length === 0 ? t("empty") : t("emptyArchived") }} />
          {whole.length > 0 && (
            <Anchor component={Link} to={projectTabPath(projectId, "archive")} size="sm">
              {t("openArchive")}
            </Anchor>
          )}
        </Stack>
      ) : (
        <CatalogTable<ShiftSummary>
          tableId={`shifts-${projectId}`}
          label={t("table")}
          rows={shifts}
          rowKey={(shift) => shift.id}
          onRowClick={openShift}
          columns={columns}
          card={shiftCard}
        />
      )}
    </QueryState>
  );
};
