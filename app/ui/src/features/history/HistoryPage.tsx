import type { UsageOverview, UsageTotals } from "@contracts/history";
import { classNames } from "@core/class-names";
import { NAMESPACES } from "@core/constants";
import { Group, Paper, SegmentedControl, Stack, Text } from "@mantine/core";
import { useFormat } from "@shared/format";
import { QueryState } from "@shared/ui/QueryState";
import surfaces from "@shared/ui/surfaces.module.css";
import { IconArrowUpRight, IconChartBar, IconClock, IconPlayerPause, IconSparkles, IconStack2, IconUsers } from "@tabler/icons-react";
import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { useSearchParams } from "react-router";
import { useUsage } from "./api";
import classes from "./history.module.css";
import { byWorkingTime, modelEntries, type UsageEntry } from "./usage-views";

const VIEWS = { projects: "projects", models: "models", teammates: "teammates" } as const;
type View = (typeof VIEWS)[keyof typeof VIEWS];
const VIEW_PARAM = "view";
/** Teammates only tell something apart once more than one person has filed a shift. */
const TEAMMATES_FROM = 2;

const isView = (value: string | null): value is View => Object.values<string | null>(VIEWS).includes(value);

const Tile = ({ icon, label, value, note }: Readonly<{ icon: ReactNode; label: string; value: string; note: string }>) => (
  <Paper className={classNames(classes.tile, surfaces.glass)}>
    <Group gap={6} c="dimmed">
      {icon}
      <Text size="xs" tt="uppercase" fw={500} style={{ letterSpacing: "0.06em" }}>
        {label}
      </Text>
    </Group>
    <Text fz={28} fw={600} mt={4} style={{ letterSpacing: "-0.02em" }}>
      {value}
    </Text>
    <Text size="xs" c="dimmed">
      {note}
    </Text>
  </Paper>
);

const Totals = ({ total }: Readonly<{ total: UsageTotals }>) => {
  const { t } = useTranslation(NAMESPACES.history);
  const format = useFormat();
  return (
    <div className={classes.tiles}>
      <Tile icon={<IconClock size={14} />} label={t("tiles.working")} value={format.duration(total.workingSeconds)} note={t("tiles.workingNote")} />
      <Tile icon={<IconPlayerPause size={14} />} label={t("tiles.paused")} value={format.duration(total.pausedSeconds)} note={t("tiles.pausedNote")} />
      <Tile icon={<IconArrowUpRight size={14} />} label={t("tiles.input")} value={format.compact(total.input)} note={t("tiles.inputNote")} />
      <Tile icon={<IconSparkles size={14} />} label={t("tiles.output")} value={format.compact(total.output)} note={t("tiles.outputNote")} />
    </div>
  );
};

/** One ranked view: each row's share of working time as a bar, then its figures. */
const Board = ({ view, entries, footer }: Readonly<{ view: View; entries: readonly UsageEntry[]; footer: ReactNode }>) => {
  const { t } = useTranslation(NAMESPACES.history);
  const { t: tAgents } = useTranslation(NAMESPACES.agents);
  const format = useFormat();
  const longest = Math.max(1, ...entries.map((entry) => entry.totals.workingSeconds ?? 0));
  const figure = (value: number | null) => (value === null ? <Text span c="dimmed">{t("notRecorded")}</Text> : format.number(value));
  const nameHeader = { [VIEWS.projects]: t("board.project"), [VIEWS.models]: t("board.model"), [VIEWS.teammates]: t("board.teammate") }[view];
  return (
    <Paper className={classNames(classes.board, surfaces.solid)}>
      <Group gap="xs" mb="md">
        <IconChartBar size={18} color="var(--mantine-primary-color-filled)" />
        <Text fw={600}>{t(`board.${view}`)}</Text>
        <Text size="sm" c="dimmed">
          {t("board.order")}
        </Text>
      </Group>
      <div className={classes.head}>
        <span>{nameHeader}</span>
        <span>{t("board.share")}</span>
        <span className={classes.figure}>{t("columns.working")}</span>
        <span className={classes.figure}>{t("columns.paused")}</span>
        <span className={classes.figure}>{t("columns.input")}</span>
        <span className={classes.figure}>{t("columns.output")}</span>
      </div>
      {entries.map((entry) => (
        <div key={entry.key} className={classes.row} data-testid="usage-row">
          <Group gap={8} wrap="nowrap">
            {entry.colour !== null && <span className={classes.dot} style={{ background: entry.colour }} />}
            <Text fw={600} truncate>
              {entry.name ?? (view === VIEWS.models ? t("modelNotRecorded") : t("unnamed"))}
            </Text>
            {entry.hosts.length > 0 && (
              <Text size="xs" c="dimmed" truncate>
                {entry.hosts.map((host) => tAgents(`hosts.${host}`, { defaultValue: host })).join(", ")}
              </Text>
            )}
          </Group>
          <div className={classes.track}>
            <div className={classes.fill} style={{ width: `${String(((entry.totals.workingSeconds ?? 0) / longest) * 100)}%`, background: entry.colour ?? undefined }} />
          </div>
          <Text className={classes.figure}>{format.duration(entry.totals.workingSeconds)}</Text>
          <Text className={classes.figure} c="dimmed">
            {format.duration(entry.totals.pausedSeconds)}
          </Text>
          <Text className={classes.figure}>{figure(entry.totals.input)}</Text>
          <Text className={classes.figure}>{figure(entry.totals.output)}</Text>
        </div>
      ))}
      {footer}
    </Paper>
  );
};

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
  const usage = useUsage();
  const [params, setParams] = useSearchParams();
  const data = usage.data;
  const teammates = (data?.byTeammate.length ?? 0) >= TEAMMATES_FROM;
  const asked = params.get(VIEW_PARAM);
  const view: View = isView(asked) && (asked !== VIEWS.teammates || teammates) ? asked : VIEWS.projects;
  const choices = [
    { value: VIEWS.projects, label: <Group gap={6} wrap="nowrap"><IconStack2 size={16} />{t("views.projects")}</Group> },
    { value: VIEWS.models, label: <Group gap={6} wrap="nowrap"><IconSparkles size={16} />{t("views.models")}</Group> },
    ...(teammates ? [{ value: VIEWS.teammates, label: <Group gap={6} wrap="nowrap"><IconUsers size={16} />{t("views.teammates")}</Group> }] : []),
  ];
  return (
    <QueryState isPending={usage.isPending} error={usage.error} onRetry={() => void usage.refetch()}>
      {data !== undefined && (
        <Stack gap="lg">
          <Group justify="space-between" align="flex-end" wrap="wrap">
            <Stack gap={2}>
              <Text fz={22} fw={600}>
                {t("title")}
              </Text>
              <Text size="sm" c="dimmed">
                {t("subtitle")}
              </Text>
            </Stack>
            <SegmentedControl
              className={surfaces.glass}
              radius="md"
              aria-label={t("title")}
              value={view}
              onChange={(value) => { setParams(value === VIEWS.projects ? {} : { [VIEW_PARAM]: value }, { replace: true }); }}
              data={choices}
            />
          </Group>
          <Totals total={data.total} />
          <Board
            view={view}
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
  );
};
