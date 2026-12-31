import { useListColumns } from "@shared/table/list-columns";
import type { ShiftSummary } from "@contracts/shifts";
import { AGENT_ROLES, SHIFT_PLACES, SHIFT_STATES } from "@contracts/shifts";
import { ACTION_KINDS } from "@contracts/catalog";
import type { ColumnInput } from "@adapttable/mantine";
import { NAMESPACES } from "@core/constants";
import { toggled } from "@core/lists";
import { Badge, Button, Checkbox, Group, Stack, Text } from "@mantine/core";
import { CatalogTable } from "@shared/table/CatalogTable";
import type { TFunction } from "i18next";
import { IconArchive, IconListCheck } from "@tabler/icons-react";
import { useCallback, useMemo, useState } from "react";
import { fillPath } from "@shared/api/paths";
import { useAction } from "@shared/catalog/context";
import { useFormat } from "@shared/format";
import { projectTabPath } from "@shared/project-tabs";
import { PageAction } from "@shared/ui/PageActions";
import { QueryState } from "@shared/ui/QueryState";
import { StateView } from "@shared/ui/StateView";
import { StayedWorktrees } from "@shared/worktrees/StayedWorktrees";
import { useTranslation } from "react-i18next";
import { useNavigate } from "react-router";
import { AgentsAtWork } from "./AgentsAtWork";
import { ArchiveButton } from "./ArchiveShift";
import { useDeleting } from "./DeleteShift";
import { PausedMenu } from "./PausedMenu";
import { ArchivingLine, useArchiving } from "./use-archiving";
import { useShifts, useTimelines } from "./api";
import { type AtWork, atWork } from "./at-work";
import { SHIFTS_PAGE_PATHS } from "./paths";
import { PauseLine } from "./PausedShift";
import { byStanding, withAgents } from "./shift-insights";
import { ShiftCard, shiftColumns } from "./shift-list";
import { isArchivable, isPaused, isUnended, LIVE_STANDINGS, placeInList, standingKey, STANDING_COLOURS, standingOf } from "@shared/shifts/standing";
import { enumOf, projectIdField } from "@shared/catalog/arguments";
import { plainWords } from "@shared/markdown/parse";

const NO_ITEMS: ReadonlyMap<string, AtWork> = new Map();

/** What a shift that is not filed does now: who works on it, why it is paused, or that it is finished and lacks evidence or waits to be ended or filed. */
const NowLine = ({ shift, work }: Readonly<{ shift: ShiftSummary; work: AtWork | undefined }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  if (isPaused(shift)) return <PauseLine pause={shift.pause} />;
  if (shift.state === SHIFT_STATES.armed) return work === undefined ? null : <AgentsAtWork work={work} />;
  if (standingOf(shift) !== SHIFT_STATES.ended) return null;
  const waits = (): string => {
    if (shift.evidenceMissing !== undefined) return t("evidenceMissing.count", { number: shift.evidenceMissing.length });
    return t(isUnended(shift) ? "notEnded" : "notFiled");
  };
  return <Text size="xs" c="dimmed">{waits()}</Text>;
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
  sortValue: placeInList,
  filter: { type: "select", external: true, options: LIVE_STANDINGS.map((standing) => ({ value: standing, label: t(`state.${standing}`) })), getValue: standingOf },
  accessor: (shift) => <StandingCell shift={shift} work={works.get(shift.id)} />,
});

/** A project's shifts that are not filed: the ones at work, paused or finished, each with its progress, time and tokens. */
export const ShiftsPanel = ({ projectId }: Readonly<{ projectId: string }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const { t: tCommon } = useTranslation();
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
  const archivable = shifts.filter(isArchivable);
  const [chosen, setChosen] = useState<readonly string[]>([]);
  const { ask, filed, stateOf, dialog } = useArchiving(projectId, archivable, (id) => { setChosen((now) => now.filter((one) => one !== id)); });
  // One on its way to the Archive is asked about no second time.
  const askable = archivable.filter((shift) => !stateOf(shift).busy);
  const finished = askable.filter((shift) => standingOf(shift) === SHIFT_STATES.ended);
  const picked = askable.filter((shift) => chosen.includes(shift.id));
  const choose = useCallback((id: string, on: boolean) => { setChosen((now) => toggled(now, id, on)); }, []);
  const pick = useCallback(
    (shift: ShiftSummary) =>
      isArchivable(shift) && (
        <Checkbox size="sm" aria-label={t("archiving.one", { title: plainWords(shift.title) })} checked={chosen.includes(shift.id)} onClick={(event) => { event.stopPropagation(); }} onChange={(event) => { choose(shift.id, event.currentTarget.checked); }} />
      ),
    [choose, chosen, t],
  );
  const deleting = useDeleting(projectId);
  const askToDelete = deleting.ask;
  // A paused shift is there to go on with, so closing it waits behind its menu.
  const pausedMenu = useCallback((shift: ShiftSummary) => <PausedMenu shift={shift} disabled={stateOf(shift).busy} onArchive={() => { ask([shift]); }} onDelete={() => { askToDelete(shift); }} />, [ask, askToDelete, stateOf]);
  const archiveOne = useCallback((shift: ShiftSummary) => isPaused(shift) ? null : <ArchiveButton shift={shift} size="xs" loading={stateOf(shift).busy} onArchive={() => { ask([shift]); }} />, [ask, stateOf]);
  const actionsCell = useCallback((shift: ShiftSummary) => <Stack gap={4}>{archiveOne(shift) ?? pausedMenu(shift)}<ArchivingLine state={stateOf(shift)} /></Stack>, [archiveOne, pausedMenu, stateOf]);
  const shared = useListColumns();
  const columns = useMemo(
    () => [
      { key: "pick", header: t("archiving.pick"), accessor: pick },
      ...shiftColumns(t, format, shared, standingColumn(t, works)),
      { key: "actions", header: tCommon("columns.actions"), accessor: actionsCell },
    ],
    [t, tCommon, format, shared, works, pick, actionsCell],
  );
  const openShift = useCallback((shift: ShiftSummary) => void navigate(fillPath(SHIFTS_PAGE_PATHS.shift, { projectId, shiftId: shift.id })), [navigate, projectId]);
  const shiftCard = useCallback(
    (shift: ShiftSummary) => (
      <ShiftCard shift={shift} pick={pick(shift)} menu={isPaused(shift) && pausedMenu(shift)} actions={archiveOne(shift)}>
        <NowLine shift={shift} work={works.get(shift.id)} />
        <ArchivingLine state={stateOf(shift)} />
      </ShiftCard>
    ),
    [works, pick, archiveOne, pausedMenu, stateOf],
  );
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
      <StayedWorktrees projectId={projectId} shiftIds={filed} />
      {shifts.length === 0 ? (
        <StateView
          state={{
            kind: "empty",
            icon: IconListCheck,
            ...(whole.length === 0
              ? { title: t("emptyTitle"), message: t("empty") }
              : { title: t("emptyArchivedTitle"), message: t("emptyArchived"), link: { label: t("openArchive"), to: projectTabPath(projectId, "archive") } }),
            action: { label: t("openPlans"), to: projectTabPath(projectId, "plans") },
          }}
        />
      ) : (
        <Stack gap="sm">
          {finished.length > 0 && <PageAction label={t("archiving.allFinished")} icon={<IconArchive size={16} />} onClick={() => { ask(finished); }} />}
          {/* The room for what is chosen is kept while a shift can be, so choosing one never moves the list under the pointer. */}
          {archivable.length > 0 && (
            <Group justify="flex-end" gap="xs" mih={32} data-testid="archive-bar">
              {picked.length > 0 && (
                <>
                  <Text size="sm">{t("archiving.count", { number: picked.length })}</Text>
                  <Button size="compact-sm" variant="subtle" onClick={() => { setChosen([]); }}>
                    {t("archiving.clear")}
                  </Button>
                  <Button size="compact-sm" leftSection={<IconArchive size={14} />} onClick={() => { ask(picked); }}>
                    {t("archiving.chosen")}
                  </Button>
                </>
              )}
            </Group>
          )}
        <CatalogTable<ShiftSummary>
          tableId={`shifts-${projectId}`}
          label={t("table")}
          rows={shifts}
          rowKey={(shift) => shift.id}
          onRowClick={openShift}
          columns={columns}
          card={shiftCard}
        />
        </Stack>
      )}
      {dialog}
      {deleting.dialog}
    </QueryState>
  );
};
