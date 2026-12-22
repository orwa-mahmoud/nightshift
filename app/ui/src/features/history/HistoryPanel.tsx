import type { ProjectHistory } from "@contracts/history";
import { NAMESPACES } from "@core/constants";
import { Anchor, Stack } from "@mantine/core";
import { useFormat } from "@shared/format";
import { useViewParam } from "@shared/hooks/use-view-param";
import { projectShiftPath, projectTabPath } from "@shared/project-tabs";
import { useProjectHistory } from "@shared/records/api";
import { QueryState } from "@shared/ui/QueryState";
import { StatTile, StatTiles } from "@shared/ui/StatTile";
import { StateView } from "@shared/ui/StateView";
import { ViewSwitch } from "@shared/ui/ViewSwitch";
import { IconArrowUpRight, IconClock, IconListCheck, IconNotes, IconPlayerPause, IconSparkles } from "@tabler/icons-react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";
import { CondensedSubjects } from "./CondensedSubjects";
import { DeleteOriginals } from "./DeleteOriginals";
import { DeliverySummaries } from "./DeliverySummaries";
import { UsageBoard } from "./UsageBoard";
import { byWorkingTime, modelEntries, type UsageEntry } from "./usage-views";

const VIEWS = { summaries: "summaries", time: "time", models: "models" } as const;
type View = (typeof VIEWS)[keyof typeof VIEWS];

/** The shifts the usage names; one that is not filed leads to its page. */
const shiftEntries = ({ projectId, usage }: ProjectHistory): readonly UsageEntry[] =>
  byWorkingTime(usage.byShift.map(({ shift, filed, totals }) => ({ key: shift, name: shift, colour: null, hosts: [], totals, ...(filed ? {} : { to: projectShiftPath(projectId, shift) }) })));

/**
 * One project's history: its totals, then what each condensed shift delivered and what is still in force
 * from it, or its time and tokens by shift or by model, one view at a time. The filed shifts themselves are in the Archive.
 */
export const HistoryPanel = ({ projectId }: Readonly<{ projectId: string }>) => {
  const { t } = useTranslation(NAMESPACES.history);
  const format = useFormat();
  const history = useProjectHistory(projectId);
  const [view, show] = useViewParam<View>("by", Object.values(VIEWS));
  const data = history.data;
  const icons = { [VIEWS.summaries]: <IconNotes size={16} />, [VIEWS.time]: <IconListCheck size={16} />, [VIEWS.models]: <IconSparkles size={16} /> };
  const nothingCondensed = data?.summaries.length === 0 && data.condensed === null && data.subjects.length === 0;
  if (nothingCondensed && data.usage.byShift.length === 0) return <StateView state={{ kind: "empty", message: t("nothingYet") }} />;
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
          <ViewSwitch label={t("title")} value={view} onChange={show} options={Object.values(VIEWS).map((value) => ({ value, label: t(`views.${value}`), icon: icons[value] }))} />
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
          {view === VIEWS.time && (
            <UsageBoard
              title={t("board.shifts")}
              nameHeader={t("board.shift")}
              unnamed={t("unnamed")}
              entries={shiftEntries(data)}
            />
          )}
          {view === VIEWS.models && <UsageBoard title={t("board.models")} nameHeader={t("board.model")} unnamed={t("modelNotRecorded")} entries={modelEntries(data.usage.byModel)} />}
        </Stack>
      )}
    </QueryState>
  );
};
