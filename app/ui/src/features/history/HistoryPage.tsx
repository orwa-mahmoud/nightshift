import type { UsageOverview } from "@contracts/history";
import { NAMESPACES } from "@core/constants";
import { Group, Stack, Text } from "@mantine/core";
import { useFormat } from "@shared/format";
import { projectNames } from "@shared/project-names";
import { projectTabPath } from "@shared/project-tabs";
import { useProjects } from "@shared/projects/use-projects";
import { useViewParam } from "@shared/hooks/use-view-param";
import { InPageBar, PageHeading } from "@shared/ui/PageActions";
import { QueryState } from "@shared/ui/QueryState";
import { StatTile, StatTiles } from "@shared/ui/StatTile";
import { StateView } from "@shared/ui/StateView";
import { ViewSwitch } from "@shared/ui/ViewSwitch";
import { IconArrowUpRight, IconClock, IconPlayerPause, IconSparkles, IconStack2, IconUsers } from "@tabler/icons-react";
import { useMemo } from "react";
import { useTranslation } from "react-i18next";
import { useUsage } from "./api";
import { UsageBoard } from "./UsageBoard";
import { modelChoices, PERIODS, periodBounds } from "./usage-filter";
import { UsageFilters, useUsageFilterState } from "./UsageFilters";
import { byWorkingTime, modelEntries, type UsageEntry } from "./usage-views";

const VIEWS = { projects: "projects", models: "models", teammates: "teammates" } as const;
type View = (typeof VIEWS)[keyof typeof VIEWS];
/** Teammates only tell something apart once more than one person has started a shift. */
const TEAMMATES_FROM = 2;

type NamedProject = UsageOverview["projects"][number];

/** What the History page calls a project: its name, with the folder it is in when another one has the same name. */
const useProjectName = (): ((project: NamedProject) => string) => {
  const { data } = useProjects();
  const names = useMemo(() => projectNames(data?.projects ?? []), [data]);
  return ({ projectId, name }) => names.get(projectId) ?? name;
};

const entriesOf = (view: View, data: UsageOverview, nameOf: (project: NamedProject) => string): readonly UsageEntry[] => {
  if (view === VIEWS.models) return modelEntries(data.byModel);
  if (view === VIEWS.teammates) {
    return byWorkingTime(data.byTeammate.map((teammate) => ({ key: teammate.teammate ?? "", name: teammate.teammate, colour: null, hosts: [], totals: teammate.totals })));
  }
  return byWorkingTime(data.byProject.map((project) => ({ key: project.projectId, name: nameOf(project), colour: null, hosts: [], totals: project.totals, to: projectTabPath(project.projectId, "history") })));
};

/**
 * The usage the filter asks for. The period alone names the models, projects and teammates to pick
 * from; the chosen ones then narrow it together, a model by every spelling the records use for it.
 */
const useFilteredUsage = () => {
  const filter = useUsageFilterState();
  const { period, from, to, model, project, teammate } = filter.state;
  const bounds = useMemo(() => periodBounds(period, new Date(), { from, to }), [period, from, to]);
  const inPeriod = useUsage(bounds);
  const choices = useMemo(() => modelChoices(inPeriod.data?.models ?? []), [inPeriod.data]);
  const chosen = choices.find((choice) => choice.name === model);
  const projects = inPeriod.data?.projects ?? [];
  const people = inPeriod.data?.teammates ?? [];
  const teammates = people.length >= TEAMMATES_FROM ? people : [];
  // One the period does not hold, as from an older link, narrows nothing.
  const narrowed = {
    ...(chosen === undefined ? {} : { models: chosen.models }),
    ...(projects.some(({ projectId }) => projectId === project) && project !== null ? { projects: [project] } : {}),
    ...(teammate !== null && teammates.includes(teammate) ? { teammates: [teammate] } : {}),
  };
  const any = Object.keys(narrowed).length > 0;
  const chosenOnly = useUsage(bounds !== undefined && any ? { ...bounds, ...narrowed } : undefined);
  return { filter, choices, projects, teammates, unfiltered: period === PERIODS.all && !any, noDays: bounds === undefined, reversed: bounds === undefined && from !== null && to !== null, usage: any ? chosenOnly : inPeriod };
};

/** Usage across every project: the totals, then one view at a time by project, model or teammate, for the period, project, teammate and model chosen. */
export const HistoryPage = () => {
  const { t } = useTranslation(NAMESPACES.history);
  const format = useFormat();
  const { filter, choices, projects, teammates: people, unfiltered, noDays, reversed, usage } = useFilteredUsage();
  const nameOf = useProjectName();
  const data = usage.data;
  const teammates = people.length > 0;
  const views: View[] = teammates ? [VIEWS.projects, VIEWS.models, VIEWS.teammates] : [VIEWS.projects, VIEWS.models];
  const [view, show] = useViewParam("by", views);
  const icons = { [VIEWS.projects]: <IconStack2 size={16} />, [VIEWS.models]: <IconSparkles size={16} />, [VIEWS.teammates]: <IconUsers size={16} /> };
  const names = { [VIEWS.projects]: t("board.project"), [VIEWS.models]: t("board.model"), [VIEWS.teammates]: t("board.teammate") };
  const entries = data === undefined ? [] : entriesOf(view, data, nameOf);
  return (
    <>
      <PageHeading name={t("title")} />
      <InPageBar slot="tools">
        <UsageFilters filter={filter} choices={choices} projects={projects.map((project) => ({ ...project, name: nameOf(project) }))} teammates={people} reversed={reversed} />
      </InPageBar>
      <InPageBar slot="sections">
        <ViewSwitch inBar label={t("title")} value={view} onChange={show} options={views.map((value) => ({ value, label: t(`views.${value}`), icon: icons[value] }))} />
      </InPageBar>
      {noDays ? (
        <StateView state={{ kind: "empty", message: t(reversed ? "filters.reversed" : "filters.pickDays") }} />
      ) : (
        <QueryState isPending={usage.isPending} error={usage.error} hasData={data !== undefined} onRetry={() => void usage.refetch()}>
          {data !== undefined && unfiltered && entries.length === 0 && <StateView state={{ kind: "empty", message: t("nothingYet") }} />}
          {data !== undefined && !(unfiltered && entries.length === 0) && (
            <Stack gap="lg" style={{ opacity: usage.isPlaceholderData ? 0.6 : 1, transition: "opacity 120ms ease" }}>
              <StatTiles>
                <StatTile icon={<IconClock size={14} />} label={t("tiles.working")} value={format.duration(data.total.workingSeconds)} note={t("tiles.workingNote")} />
                <StatTile icon={<IconPlayerPause size={14} />} label={t("tiles.paused")} value={format.duration(data.total.pausedSeconds)} note={t("tiles.pausedNote")} />
                <StatTile icon={<IconArrowUpRight size={14} />} label={t("tiles.input")} value={format.compact(data.total.input)} note={t("tiles.inputNote")} />
                <StatTile icon={<IconSparkles size={14} />} label={t("tiles.output")} value={format.compact(data.total.output)} note={t("tiles.outputNote")} />
              </StatTiles>
              {entries.length === 0 ? (
                <StateView state={{ kind: "empty", message: t("filters.empty") }} />
              ) : (
                <UsageBoard
                  title={t(`board.${view}`)}
                  nameHeader={names[view]}
                  unnamed={view === VIEWS.models ? t("modelNotRecorded") : t("unnamed")}
                  entries={entries}
                  footer={
                    !teammates && (
                      <Group gap={6} justify="flex-end" mt="sm" c="dimmed">
                        <IconUsers size={14} />
                        <Text size="xs">{t("teammatesLater")}</Text>
                      </Group>
                    )
                  }
                />
              )}
            </Stack>
          )}
        </QueryState>
      )}
    </>
  );
};
