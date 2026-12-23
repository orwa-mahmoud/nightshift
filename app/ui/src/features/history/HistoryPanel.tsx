import type { ProjectHistory, UsageTotals } from "@contracts/history";
import { NAMESPACES } from "@core/constants";
import { Anchor, Stack } from "@mantine/core";
import { useFormat } from "@shared/format";
import { useViewParam } from "@shared/hooks/use-view-param";
import { HISTORY_COMPUTER_VIEW, HISTORY_VIEW_PARAM, projectShiftPath, projectTabPath } from "@shared/project-tabs";
import { useProjectHistory } from "@shared/records/api";
import { QueryState } from "@shared/ui/QueryState";
import { StatTile, StatTiles } from "@shared/ui/StatTile";
import { StateView } from "@shared/ui/StateView";
import { ViewSwitch } from "@shared/ui/ViewSwitch";
import { IconArrowUpRight, IconClock, IconDeviceDesktopAnalytics, IconListCheck, IconNotes, IconPlayerPause, IconSparkles } from "@tabler/icons-react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";
import { useProjectComputerUse } from "./api";
import { ComputerShifts } from "./ComputerShifts";
import { ComputerTiles } from "./ComputerTiles";
import { CondensedSubjects } from "./CondensedSubjects";
import { DeleteOriginals } from "./DeleteOriginals";
import { DeliverySummaries } from "./DeliverySummaries";
import { UsageBoard } from "./UsageBoard";
import { byWorkingTime, modelEntries, type UsageEntry } from "./usage-views";

const VIEWS = { summaries: "summaries", time: "time", models: "models", computer: HISTORY_COMPUTER_VIEW } as const;
type View = (typeof VIEWS)[keyof typeof VIEWS];

/** The shifts the usage names, live and filed, each leading to its page. */
const shiftEntries = ({ projectId, usage }: ProjectHistory): readonly UsageEntry[] =>
  byWorkingTime(usage.byShift.map(({ shift, id, title, totals }) => ({ key: id, name: title ?? shift, colour: null, hosts: [], totals, to: projectShiftPath(projectId, id) })));

/** The time and the tokens of all the project's shifts together. */
const UsageTiles = ({ total }: Readonly<{ total: UsageTotals }>) => {
  const { t } = useTranslation(NAMESPACES.history);
  const format = useFormat();
  return (
    <StatTiles>
      <StatTile icon={<IconClock size={14} />} label={t("tiles.working")} value={format.duration(total.workingSeconds)} />
      <StatTile icon={<IconPlayerPause size={14} />} label={t("tiles.paused")} value={format.duration(total.pausedSeconds)} />
      <StatTile icon={<IconArrowUpRight size={14} />} label={t("tiles.input")} value={format.compact(total.input)} />
      <StatTile icon={<IconSparkles size={14} />} label={t("tiles.output")} value={format.compact(total.output)} />
    </StatTiles>
  );
};

/**
 * One project's history: its totals, then what each condensed shift delivered and what is still in force
 * from it, its time and tokens by shift or by model, or what its shifts use of the computer, one view at a time.
 * The filed shifts themselves are in the Archive. While a shift is `running`, the figures of the moment are read again and again.
 */
export const HistoryPanel = ({ projectId, running = false }: Readonly<{ projectId: string; running?: boolean }>) => {
  const { t } = useTranslation(NAMESPACES.history);
  const history = useProjectHistory(projectId);
  const [asked, show] = useViewParam<View>(HISTORY_VIEW_PARAM, Object.values(VIEWS));
  const computer = useProjectComputerUse(projectId, running && asked === VIEWS.computer);
  // An older core has no figures of the computer, and then neither has the history.
  const views = Object.values(VIEWS).filter((each) => each !== VIEWS.computer || computer.data !== null);
  const view = views.includes(asked) ? asked : VIEWS.summaries;
  const data = history.data;
  const icons = { [VIEWS.summaries]: <IconNotes size={16} />, [VIEWS.time]: <IconListCheck size={16} />, [VIEWS.models]: <IconSparkles size={16} />, [VIEWS.computer]: <IconDeviceDesktopAnalytics size={16} /> };
  const nothingCondensed = data?.summaries.length === 0 && data.condensed === null && data.subjects.length === 0;
  const nothingUsed = nothingCondensed && data.usage.byShift.length === 0;
  // A first shift that has only just begun can have figures of the computer before anything else.
  const undecided = nothingUsed && computer.isPending;
  const board = (title: string, nameHeader: string, unnamed: string, entries: readonly UsageEntry[]) =>
    entries.length === 0 ? <StateView state={{ kind: "empty", message: t("noUsage") }} /> : <UsageBoard title={title} nameHeader={nameHeader} unnamed={unnamed} entries={entries} />;
  if (nothingUsed && !undecided && (computer.data?.shifts.length ?? 0) === 0) return <StateView state={{ kind: "empty", message: t("nothingYet") }} />;
  return (
    <QueryState isPending={history.isPending || undecided} error={history.error} hasData={data !== undefined && !undecided} onRetry={() => void history.refetch()}>
      {data !== undefined && (
        <Stack gap="lg">
          {view === VIEWS.computer ? computer.data != null && <ComputerTiles use={computer.data} running={running} /> : <UsageTiles total={data.usage.total} />}
          <ViewSwitch label={t("title")} value={view} onChange={show} options={views.map((value) => ({ value, label: t(`views.${value}`), icon: icons[value] }))} />
          {view === VIEWS.summaries && (
            <>
              {nothingCondensed && (
                <Stack gap="xs" align="center">
                  <StateView state={{ kind: "empty", message: t("nothingCondensed") }} />
                  <Anchor component={Link} to={projectTabPath(projectId, "archive")} size="sm">
                    {t("openArchive")}
                  </Anchor>
                </Stack>
              )}
              <DeleteOriginals projectId={projectId} summaries={data.summaries} />
              <DeliverySummaries projectId={projectId} summaries={data.summaries} />
              <CondensedSubjects projectId={projectId} history={data} />
            </>
          )}
          {view === VIEWS.time && board(t("board.shifts"), t("board.shift"), t("unnamed"), shiftEntries(data))}
          {view === VIEWS.models && board(t("board.models"), t("board.model"), t("modelNotRecorded"), modelEntries(data.usage.byModel))}
          {view === VIEWS.computer && (
            <QueryState isPending={computer.isPending} error={computer.error} hasData={computer.data !== undefined} onRetry={() => void computer.refetch()}>
              {computer.data != null && <ComputerShifts projectId={projectId} use={computer.data} />}
            </QueryState>
          )}
        </Stack>
      )}
    </QueryState>
  );
};
