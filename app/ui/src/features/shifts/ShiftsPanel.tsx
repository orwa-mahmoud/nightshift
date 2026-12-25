import type { ShiftSummary } from "@contracts/shifts";
import { AGENT_ROLES, SHIFT_PLACES, SHIFT_STATES } from "@contracts/shifts";
import { ACTION_KINDS, NO_ARGUMENTS } from "@contracts/catalog";
import type { ColumnInput } from "@adapttable/mantine";
import { NAMESPACES } from "@core/constants";
import { toggled } from "@core/lists";
import { Anchor, Badge, Button, Checkbox, Group, Stack, Text } from "@mantine/core";
import { CatalogTable } from "@shared/table/CatalogTable";
import type { TFunction } from "i18next";
import { IconArchive } from "@tabler/icons-react";
import { useQueryClient } from "@tanstack/react-query";
import { useCallback, useMemo, useState } from "react";
import { fillPath } from "@shared/api/paths";
import { useAction } from "@shared/catalog/context";
import { useClick } from "@shared/catalog/use-click";
import { useFormat } from "@shared/format";
import { projectTabPath } from "@shared/project-tabs";
import { PageAction } from "@shared/ui/PageActions";
import { QueryState } from "@shared/ui/QueryState";
import { StateView } from "@shared/ui/StateView";
import { useTranslation } from "react-i18next";
import { Link, useNavigate } from "react-router";
import { AgentsAtWork } from "./AgentsAtWork";
import { requestFields, requestsArgument } from "./archive-choices";
import { ArchiveDialog } from "./ArchiveDialog";
import { ArchiveDidNotWork, ArchiveStopped, type ArchiveStop, stopOf } from "./ArchiveDidNotWork";
import { ArchiveButton, archiveShifts, refreshAfterArchiving } from "./ArchiveShift";
import { useShifts, useTimelines } from "./api";
import { type AtWork, atWork } from "./at-work";
import { SHIFTS_PAGE_PATHS } from "./paths";
import { PauseLine } from "./PausedShift";
import { byStanding, withAgents } from "./shift-insights";
import { DATE_COLUMNS, ShiftCard, shiftColumns } from "./shift-list";
import { isArchivable, isPaused, isUnended, LIVE_STANDINGS, placeInList, standingKey, STANDING_COLOURS, standingOf } from "@shared/shifts/standing";
import { enumOf, projectIdField, textListArgument } from "@shared/catalog/arguments";
import { plainWords } from "@shared/markdown/parse";

/** The catalog action that archives shifts of the Shifts tab, one or several. */
const ARCHIVE_MANY_KEY = "shifts.archive";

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
  const queryClient = useQueryClient();
  const { call, busy, error } = useClick();
  const [stop, setStop] = useState<ArchiveStop | null>(null);
  const archivable = shifts.filter(isArchivable);
  const finished = archivable.filter((shift) => standingOf(shift) === SHIFT_STATES.ended);
  const [chosen, setChosen] = useState<readonly string[]>([]);
  const picked = archivable.filter((shift) => chosen.includes(shift.id));
  /** The shifts the archive dialog asks about, kept while it closes so its words do not change under it. */
  const [asked, setAsked] = useState<readonly ShiftSummary[]>([]);
  const [asking, setAsking] = useState(false);
  const ask = useCallback((some: readonly ShiftSummary[]) => { setAsked(some); setAsking(true); }, []);
  const choose = useCallback((id: string, on: boolean) => { setChosen((now) => toggled(now, id, on)); }, []);
  const pick = useCallback(
    (shift: ShiftSummary) =>
      isArchivable(shift) && (
        <Checkbox size="sm" aria-label={t("archiving.one", { title: plainWords(shift.title) })} checked={chosen.includes(shift.id)} onClick={(event) => { event.stopPropagation(); }} onChange={(event) => { choose(shift.id, event.currentTarget.checked); }} />
      ),
    [choose, chosen, t],
  );
  // A paused shift is there to go on with: its own page and the tick beside it archive it.
  const archiveOne = useCallback((shift: ShiftSummary) => isPaused(shift) ? null : <ArchiveButton shift={shift} size="xs" loading={busy !== null && asked.some((one) => one.id === shift.id)} onArchive={() => { ask([shift]); }} />, [ask, asked, busy]);
  const columns = useMemo(
    () => [
      { key: "pick", header: t("archiving.pick"), accessor: pick },
      ...shiftColumns(t, format, standingColumn(t, works)),
      { key: "actions", header: tCommon("columns.actions"), accessor: archiveOne },
    ],
    [t, tCommon, format, works, pick, archiveOne],
  );
  const openShift = useCallback((shift: ShiftSummary) => void navigate(fillPath(SHIFTS_PAGE_PATHS.shift, { projectId, shiftId: shift.id })), [navigate, projectId]);
  const shiftCard = useCallback(
    (shift: ShiftSummary) => (
      <ShiftCard shift={shift} pick={pick(shift)} actions={archiveOne(shift)}>
        <NowLine shift={shift} work={works.get(shift.id)} />
      </ShiftCard>
    ),
    [works, pick, archiveOne],
  );
  const ids = all.map((shift) => shift.id);
  const archivableIds = archivable.map((shift) => shift.id);

  useAction(
    () => ({
      descriptor: {
        key: ARCHIVE_MANY_KEY,
        kind: ACTION_KINDS.destructive,
        description: "Archive shifts of the project that are finished or paused, one or several: each unfinished item becomes a draft or is closed as already done or not needed, each open decision is kept open in the project or answered first, open findings go to the project, and each folder moves to the Archive. A paused shift cannot be resumed afterwards. A shift does not move while an item or decision of it has no choice: ask the person about each. A shift at work is stopped first.",
        projectArgument: "projectId",
        arguments: NO_ARGUMENTS,
        jsonSchema: {
          type: "object",
          properties: {
            projectId: projectIdField(projectId),
            shiftIds: { type: "array", items: { type: "string", enum: enumOf(archivableIds) }, minItems: 1, uniqueItems: true, description: "The shifts to archive." },
            choices: {
              type: "array",
              items: {
                type: "object",
                properties: { shiftId: { type: "string", enum: enumOf(archivableIds) }, ...requestFields(archivable) },
                required: ["shiftId"],
                additionalProperties: false,
              },
              description: "What was chosen about the open work of each shift; one that leaves no item or decision open needs none.",
            },
          },
          required: ["projectId", "shiftIds"],
          additionalProperties: false,
        },
      },
      isAvailable: () => archivableIds.length > 0,
      run: (args) => {
        const wanted = textListArgument(args.shiftIds, "shiftIds");
        const other = wanted.filter((id) => !archivableIds.includes(id));
        const not = other.length === 0 ? "" : `, not ${other.join(", ")}`;
        if (wanted.length === 0 || not !== "") throw new Error(`shiftIds must name finished or paused shifts of the project ${projectId}${not}`);
        // What was archived before a refusal stays archived, so every list is read again either way.
        setStop(null);
        return archiveShifts(projectId, wanted, requestsArgument(args.choices))
          .catch((cause: unknown) => {
            setStop(stopOf(cause, wanted[0] ?? "", wanted, []));
            throw cause instanceof ArchiveStopped ? (cause.cause ?? cause) : cause;
          })
          .finally(() => {
            setChosen([]);
            refreshAfterArchiving(queryClient, projectId);
          });
      },
    }),
    [projectId, archivableIds.join("|"), read.data, queryClient],
  );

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
          <StateView state={{ kind: "empty", message: whole.length === 0 ? t("empty") : t("emptyArchived"), action: { label: t("openPlans"), onClick: () => void navigate(projectTabPath(projectId, "plans")) } }} />
          {whole.length > 0 && (
            <Anchor component={Link} to={projectTabPath(projectId, "archive")} size="sm">
              {t("openArchive")}
            </Anchor>
          )}
        </Stack>
      ) : (
        <Stack gap="sm">
          {finished.length > 0 && <PageAction label={t("archiving.allFinished")} icon={<IconArchive size={16} />} disabled={busy !== null} onClick={() => { ask(finished); }} />}
          {/* The room for what is chosen is kept while a shift can be, so choosing one never moves the list under the pointer. */}
          {archivable.length > 0 && (
            <Group justify="flex-end" gap="xs" mih={32} data-testid="archive-bar">
              {picked.length > 0 && (
                <>
                  <Text size="sm">{t("archiving.count", { number: picked.length })}</Text>
                  <Button size="compact-sm" variant="subtle" onClick={() => { setChosen([]); }}>
                    {t("archiving.clear")}
                  </Button>
                  <Button size="compact-sm" leftSection={<IconArchive size={14} />} loading={busy !== null} onClick={() => { ask(picked); }}>
                    {t("archiving.chosen")}
                  </Button>
                </>
              )}
            </Group>
          )}
          {stop !== null && error !== null && <ArchiveDidNotWork projectId={projectId} stop={stop} shifts={asked} fallback={error} />}
          {stop === null && error !== null && <StateView state={{ kind: "failed", message: error }} />}
        <CatalogTable<ShiftSummary>
          tableId={`shifts-${projectId}`}
          label={t("table")}
          rows={shifts}
          rowKey={(shift) => shift.id}
          onRowClick={openShift}
          columns={columns}
          card={shiftCard}
          highestFirst={DATE_COLUMNS}
        />
        </Stack>
      )}
      <ArchiveDialog projectId={projectId} opened={asking} shifts={asked} onClose={() => { setAsking(false); }} onConfirm={(requests) => { call(ARCHIVE_MANY_KEY, { projectId, shiftIds: asked.map((shift) => shift.id), choices: Object.entries(requests).map(([shiftId, request]) => ({ shiftId, ...request })) }); }} />
    </QueryState>
  );
};
