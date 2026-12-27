import type { ProjectHistory, UsageTotals } from "@contracts/history";
import { NAMESPACES } from "@core/constants";
import { Stack } from "@mantine/core";
import { useProjectComputerUse } from "@shared/computer-use/project-use";
import { useFormat } from "@shared/format";
import { useViewParam } from "@shared/hooks/use-view-param";
import { HISTORY_COMPUTER_VIEW, HISTORY_VIEW_PARAM, projectShiftPath } from "@shared/project-tabs";
import { useProjectHistory } from "@shared/records/api";
import { QueryState } from "@shared/ui/QueryState";
import { StatTile, StatTiles } from "@shared/ui/StatTile";
import { StateView } from "@shared/ui/StateView";
import { ViewSwitch } from "@shared/ui/ViewSwitch";
import { IconArrowUpRight, IconClock, IconDeviceDesktopAnalytics, IconListCheck, IconPlayerPause, IconSparkles, IconChartBar } from "@tabler/icons-react";
import { useTranslation } from "react-i18next";
import { ComputerShifts } from "./ComputerShifts";
import { ComputerTiles } from "./ComputerTiles";
import { UsageBoard } from "./UsageBoard";
import { byWorkingTime, modelEntries, type UsageEntry } from "./usage-views";

const VIEWS = { time: "time", models: "models", computer: HISTORY_COMPUTER_VIEW } as const;
type View = (typeof VIEWS)[keyof typeof VIEWS];

/** The shifts the usage names, live and filed, each leading to its page. */
const shiftEntries = ({ projectId, usage }: ProjectHistory): readonly UsageEntry[] =>
  byWorkingTime(usage.byShift.map(({ shift, id, title, totals }) => ({ key: id, name: title ?? shift, colour: null, hosts: [], totals, to: projectShiftPath(projectId, id) })));

/** The time and the tokens of all the project's shifts together. */
const UsageTiles = ({ total }: Readonly<{ total: UsageTotals }>) => {
  const { t } = useTranslation(NAMESPACES.usage);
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
 * One project's usage: the choice of view first, then the figures of that view.
 * Time and tokens by shift or by model, or what its shifts use of the computer.
 * While a shift is `running`, the figures of the computer are read again and again.
 */
export const UsagePanel = ({ projectId, running = false }: Readonly<{ projectId: string; running?: boolean }>) => {
  const { t } = useTranslation(NAMESPACES.usage);
  const history = useProjectHistory(projectId);
  const [asked, show] = useViewParam<View>(HISTORY_VIEW_PARAM, Object.values(VIEWS));
  const computer = useProjectComputerUse(projectId, running && asked === VIEWS.computer);
  // An older core has no figures of the computer, and then neither has the usage.
  const views = Object.values(VIEWS).filter((each) => each !== VIEWS.computer || computer.data !== null);
  const view = views.includes(asked) ? asked : VIEWS.time;
  const data = history.data;
  const icons = { [VIEWS.time]: <IconListCheck size={16} />, [VIEWS.models]: <IconSparkles size={16} />, [VIEWS.computer]: <IconDeviceDesktopAnalytics size={16} /> };
  const nothingUsed = data?.usage.byShift.length === 0;
  // A first shift that has only just begun can have figures of the computer before anything else.
  const undecided = nothingUsed && computer.isPending;
  const board = (title: string, nameHeader: string, unnamed: string, entries: readonly UsageEntry[]) =>
    entries.length === 0 ? <StateView state={{ kind: "empty", message: t("noUsage") }} /> : <UsageBoard key={view} tableId={`usage-${view}-${projectId}`} title={title} nameHeader={nameHeader} unnamed={unnamed} entries={entries} />;
  if (nothingUsed && !undecided && (computer.data?.shifts.length ?? 0) === 0) {
    return (
      <Stack gap="lg">
        <ViewSwitch label={t("title")} value={view} onChange={show} options={views.map((value) => ({ value, label: t(`views.${value}`), icon: icons[value] }))} />
        <StateView state={{ kind: "empty", icon: IconChartBar, title: t("nothingYetTitle"), message: t("nothingYet") }} />
      </Stack>
    );
  }
  return (
    <QueryState isPending={history.isPending || undecided} error={history.error} hasData={data !== undefined && !undecided} onRetry={() => void history.refetch()}>
      {data !== undefined && (
        <Stack gap="lg">
          <ViewSwitch label={t("title")} value={view} onChange={show} options={views.map((value) => ({ value, label: t(`views.${value}`), icon: icons[value] }))} />
          {view === VIEWS.computer ? computer.data != null && <ComputerTiles use={computer.data} running={running} /> : <UsageTiles total={data.usage.total} />}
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
