import type { UsageOverview } from "@contracts/history";
import { NAMESPACES } from "@core/constants";
import { Group, Stack, Text } from "@mantine/core";
import { useFormat } from "@shared/format";
import { useViewParam } from "@shared/hooks/use-view-param";
import { InPageBar, PageHeading } from "@shared/ui/PageActions";
import { QueryState } from "@shared/ui/QueryState";
import { StatTile, StatTiles } from "@shared/ui/StatTile";
import { ViewSwitch } from "@shared/ui/ViewSwitch";
import { IconArrowUpRight, IconClock, IconPlayerPause, IconSparkles, IconStack2, IconUsers } from "@tabler/icons-react";
import { useTranslation } from "react-i18next";
import { useUsage } from "./api";
import { UsageBoard } from "./UsageBoard";
import { byWorkingTime, modelEntries, type UsageEntry } from "./usage-views";

const VIEWS = { projects: "projects", models: "models", teammates: "teammates" } as const;
type View = (typeof VIEWS)[keyof typeof VIEWS];
/** Teammates only tell something apart once more than one person has filed a shift. */
const TEAMMATES_FROM = 2;

const entriesOf = (view: View, data: UsageOverview): readonly UsageEntry[] => {
  if (view === VIEWS.models) return modelEntries(data.byModel);
  if (view === VIEWS.teammates) {
    return byWorkingTime(data.byTeammate.map((teammate) => ({ key: teammate.teammate ?? "", name: teammate.teammate, colour: null, hosts: [], totals: teammate.totals })));
  }
  return byWorkingTime(data.byProject.map((project) => ({ key: project.projectId, name: project.name, colour: null, hosts: [], totals: project.totals })));
};

/** Usage across every project: the totals, then one view at a time by project, model or teammate. */
export const HistoryPage = () => {
  const { t } = useTranslation(NAMESPACES.history);
  const format = useFormat();
  const usage = useUsage();
  const data = usage.data;
  const teammates = (data?.byTeammate.length ?? 0) >= TEAMMATES_FROM;
  const views: View[] = teammates ? [VIEWS.projects, VIEWS.models, VIEWS.teammates] : [VIEWS.projects, VIEWS.models];
  const [view, show] = useViewParam("by", views);
  const icons = { [VIEWS.projects]: <IconStack2 size={16} />, [VIEWS.models]: <IconSparkles size={16} />, [VIEWS.teammates]: <IconUsers size={16} /> };
  const names = { [VIEWS.projects]: t("board.project"), [VIEWS.models]: t("board.model"), [VIEWS.teammates]: t("board.teammate") };
  return (
    <>
      <PageHeading name={t("title")} />
      <QueryState isPending={usage.isPending} error={usage.error} hasData={usage.data !== undefined} onRetry={() => void usage.refetch()}>
      {data !== undefined && (
        <Stack gap="lg">
          <InPageBar slot="sections">
            <ViewSwitch inBar label={t("title")} value={view} onChange={show} options={views.map((value) => ({ value, label: t(`views.${value}`), icon: icons[value] }))} />
          </InPageBar>
          <StatTiles>
            <StatTile icon={<IconClock size={14} />} label={t("tiles.working")} value={format.duration(data.total.workingSeconds)} note={t("tiles.workingNote")} />
            <StatTile icon={<IconPlayerPause size={14} />} label={t("tiles.paused")} value={format.duration(data.total.pausedSeconds)} note={t("tiles.pausedNote")} />
            <StatTile icon={<IconArrowUpRight size={14} />} label={t("tiles.input")} value={format.compact(data.total.input)} note={t("tiles.inputNote")} />
            <StatTile icon={<IconSparkles size={14} />} label={t("tiles.output")} value={format.compact(data.total.output)} note={t("tiles.outputNote")} />
          </StatTiles>
          <UsageBoard
            title={t(`board.${view}`)}
            nameHeader={names[view]}
            unnamed={view === VIEWS.models ? t("modelNotRecorded") : t("unnamed")}
            entries={entriesOf(view, data)}
            footer={
              !teammates && (
                <Group gap={6} justify="flex-end" mt="sm" c="dimmed">
                  <IconUsers size={14} />
                  <Text size="xs">{t("teammatesLater")}</Text>
                </Group>
              )
            }
          />
        </Stack>
      )}
      </QueryState>
    </>
  );
};
