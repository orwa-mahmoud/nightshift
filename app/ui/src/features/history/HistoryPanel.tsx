import type { FiledShift } from "@contracts/history";
import { NAMESPACES } from "@core/constants";
import { Group, Stack, Text } from "@mantine/core";
import { CatalogTable } from "@shared/table/CatalogTable";
import { CardTitle } from "@shared/table/CardTitle";
import type { ColumnInput } from "@adapttable/mantine";
import { useCallback, useMemo, useState } from "react";
import type { RecordEntry } from "@shared/records/RecordReader";
import { READER_SURFACES, RecordReader } from "@shared/records/RecordReader";
import { HistoryEntryCards } from "@shared/records/SummaryCards";
import { useFormat } from "@shared/format";
import { useViewParam } from "@shared/hooks/use-view-param";
import { QueryState } from "@shared/ui/QueryState";
import { StatTile, StatTiles } from "@shared/ui/StatTile";
import { StateView } from "@shared/ui/StateView";
import { ViewSwitch } from "@shared/ui/ViewSwitch";
import { IconArchive, IconArrowUpRight, IconClock, IconListCheck, IconPlayerPause, IconSparkles } from "@tabler/icons-react";
import { useTranslation } from "react-i18next";
import { useProjectHistory } from "./api";
import { OrganizeHistory } from "./OrganizeHistory";
import { UsageBoard } from "./UsageBoard";
import { byWorkingTime, modelEntries } from "./usage-views";
import { InlineText } from "@shared/markdown/InlineText";

const VIEWS = { shifts: "shifts", time: "time", models: "models" } as const;
type View = (typeof VIEWS)[keyof typeof VIEWS];

const titleCell = (shift: FiledShift) => <InlineText text={shift.title} />;
const outcomeCell = ({ outcome }: FiledShift) =>
  outcome === null ? "—" : (
    <Text size="sm" lineClamp={3}>
      <InlineText text={outcome} />
    </Text>
  );

/** One filed shift's card: its title, how it ended and how long it took. */
const ShiftCard = ({ shift }: Readonly<{ shift: FiledShift }>) => {
  const format = useFormat();
  return (
    <Stack gap="xs" data-testid="filed-shift">
      <Group gap={8} wrap="nowrap">
        <IconArchive size={16} color="var(--mantine-primary-color-filled)" style={{ flex: "none" }} />
        <CardTitle fw={600} lineClamp={2}>
          <InlineText text={shift.title} />
        </CardTitle>
      </Group>
      {shift.outcome !== null && (
        <Text size="sm" lineClamp={3}>
          <InlineText text={shift.outcome} />
        </Text>
      )}
      <Text size="xs" c="dimmed">
        {format.span(shift.duration)}
      </Text>
    </Stack>
  );
};

/** One project's history: its totals, then its filed shifts, or its usage by run or model, one view at a time. */
export const HistoryPanel = ({ projectId }: Readonly<{ projectId: string }>) => {
  const { t } = useTranslation(NAMESPACES.history);
  const format = useFormat();
  const history = useProjectHistory(projectId);
  const [view, show] = useViewParam<View>("by", Object.values(VIEWS));
  const shiftCard = useCallback((shift: FiledShift) => <ShiftCard shift={shift} />, []);
  const [openFolder, setOpenFolder] = useState<string | null>(null);
  const openEntry = useCallback((entry: FiledShift) => { setOpenFolder(entry.folder); }, []);
  const shiftColumns = useMemo<ColumnInput<FiledShift>[]>(
    () => [
      { key: "title", header: t("columns.title"), sortable: true, sortValue: (entry) => entry.title, accessor: titleCell },
      {
        key: "outcome",
        header: t("columns.outcome"),
        accessor: outcomeCell,
      },
      { key: "duration", header: t("columns.duration"), sortable: true, sortValue: (entry) => entry.duration ?? "", accessor: (entry) => format.span(entry.duration) },
    ],
    [t, format],
  );
  const data = history.data;
  const entries = useMemo<readonly RecordEntry[]>(
    () => (data?.entries ?? []).map((entry) => ({ key: entry.folder, title: entry.title, filePath: data?.indexPath ?? null, render: () => <HistoryEntryCards entry={entry} /> })),
    [data],
  );
  const icons = { [VIEWS.shifts]: <IconArchive size={16} />, [VIEWS.time]: <IconListCheck size={16} />, [VIEWS.models]: <IconSparkles size={16} /> };
  return (
    <QueryState isPending={history.isPending} error={history.error} hasData={history.data !== undefined} onRetry={() => void history.refetch()}>
      {data !== undefined && (
        <Stack gap="lg">
          <StatTiles>
            <StatTile icon={<IconClock size={14} />} label={t("tiles.working")} value={format.duration(data.usage.total.workingSeconds)} />
            <StatTile icon={<IconPlayerPause size={14} />} label={t("tiles.paused")} value={format.duration(data.usage.total.pausedSeconds)} />
            <StatTile icon={<IconArrowUpRight size={14} />} label={t("tiles.input")} value={format.compact(data.usage.total.input)} />
            <StatTile icon={<IconSparkles size={14} />} label={t("tiles.output")} value={format.compact(data.usage.total.output)} />
          </StatTiles>
          <ViewSwitch label={t("filed")} value={view} onChange={show} options={Object.values(VIEWS).map((value) => ({ value, label: t(`views.${value}`), icon: icons[value] }))} />
          {view === VIEWS.shifts &&
            (data.entries.length === 0 ? (
              <StateView state={{ kind: "empty", message: t("empty") }} />
            ) : (
              <CatalogTable<FiledShift>
                tableId={`history-${projectId}`}
                label={t("filed")}
                rows={data.entries}
                rowKey={(entry) => entry.folder}
                onRowClick={openEntry}
                columns={shiftColumns}
                card={shiftCard}
              />
            ))}
          {view === VIEWS.time && (
            <UsageBoard
              title={t("board.shifts")}
              nameHeader={t("board.shift")}
              unnamed={t("unnamed")}
              entries={byWorkingTime(data.usage.byShift.map((shift) => ({ key: shift.shift, name: shift.shift, colour: null, hosts: [], totals: shift.totals })))}
            />
          )}
          <RecordReader projectId={projectId} entries={entries} openKey={openFolder} onOpen={setOpenFolder} surface={READER_SURFACES.dialog} />
          {view === VIEWS.models && <UsageBoard title={t("board.models")} nameHeader={t("board.model")} unnamed={t("modelNotRecorded")} entries={modelEntries(data.usage.byModel)} />}
          {/* With nothing filed there is no history to organize or clean up. */}
          {data.entries.length > 0 && <OrganizeHistory projectId={projectId} />}
        </Stack>
      )}
    </QueryState>
  );
};
