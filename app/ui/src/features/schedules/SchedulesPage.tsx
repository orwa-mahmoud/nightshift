import { ConfirmButton } from "@shared/ui/ConfirmButton";
import type { ScheduleStart, ScheduleSummary } from "@contracts/schedules";
import { CADENCES, START_OUTCOMES, WEEKDAYS, SCHEDULE_ACCESS } from "@contracts/schedules";
import { ACTION_KINDS } from "@contracts/catalog";
import { NAMESPACES, QUERY_KEYS } from "@core/constants";
import { Alert, Anchor, Badge, Button, Group, SimpleGrid, Stack, Text, Title } from "@mantine/core";
import { Dialog } from "@shared/ui/Dialog";
import { useAction } from "@shared/catalog/context";
import { useClick } from "@shared/catalog/use-click";
import { useFormat } from "@shared/format";
import { projectShiftPath } from "@shared/project-tabs";
import { readyProjects, useProjects } from "@shared/projects/use-projects";
import { CatalogTable } from "@shared/table/CatalogTable";
import { CardTitle } from "@shared/table/CardTitle";
import { useReturnFocus } from "@shared/hooks/use-return-focus";
import { PageHeading, PagePrimary } from "@shared/ui/PageActions";
import { IconCalendarRepeat, IconClock, IconFolder } from "@tabler/icons-react";
import { QueryState } from "@shared/ui/QueryState";
import { StateView } from "@shared/ui/StateView";
import { useQueryClient } from "@tanstack/react-query";
import type { ColumnInput } from "@adapttable/mantine";
import type { TFunction } from "i18next";
import { useCallback, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { Link, useSearchParams } from "react-router";
import { actOnSchedule, addSchedule, scheduleKeyOf, useScheduleStarts, useSchedules } from "./api";
import { SCHEDULE_PRESET_PARAMS } from "@shared/schedules/paths";
import { SECOND_MS } from "@core/time";
import { AddScheduleDialog, CLEAN_MODES, MISSED, OVERLAPS, PERSON, requestOf } from "./AddScheduleDialog";
import { enumOf } from "@shared/catalog/arguments";

type SchedulesT = TFunction<typeof NAMESPACES.schedules>;
type Format = ReturnType<typeof useFormat>;
const OUTCOME_COLORS: Readonly<Record<string, string>> = {
  [START_OUTCOMES.done]: "teal",
  [START_OUTCOMES.stopped]: "orange",
  [START_OUTCOMES.skipped]: "gray",
  [START_OUTCOMES.missed]: "orange",
  [START_OUTCOMES.failed]: "red",
};

const tookSeconds = (start: ScheduleStart) => (start.ended === null ? null : Math.max(0, Math.round((Date.parse(start.ended) - Date.parse(start.started)) / SECOND_MS)));

const ShiftOutcome = ({ start }: Readonly<{ start: ScheduleStart }>) => {
  const { t } = useTranslation(NAMESPACES.schedules);
  if (start.outcome === null) return <Badge variant="light">{t("starts.unfinished")}</Badge>;
  return (
    <Badge variant="light" color={OUTCOME_COLORS[start.outcome] ?? "gray"} data-testid="shift-outcome">
      {t(`outcome.${start.outcome}`)}
    </Badge>
  );
};

/** Where a start led: its shift in the project, or the conversation it held. */
const StartLink = ({ start, projectId }: Readonly<{ start: ScheduleStart; projectId: string | null }>) => {
  const { t } = useTranslation(NAMESPACES.schedules);
  if (start.shift !== null && projectId !== null) {
    return (
      <Anchor component={Link} to={projectShiftPath(projectId, start.shift)} size="sm">
        {t("starts.shift", { id: start.shift })}
      </Anchor>
    );
  }
  return start.session === null ? "—" : t("starts.session", { id: start.session });
};

const startColumnsOf = (t: SchedulesT, format: Format, projectId: string | null): ColumnInput<ScheduleStart>[] => [
  { key: "started", header: t("starts.started"), sortable: true, accessor: (start) => format.dateTime(start.started) },
  { key: "outcome", header: t("starts.outcome"), accessor: (start) => <ShiftOutcome start={start} /> },
  { key: "took", header: t("starts.took"), accessor: (start) => format.duration(tookSeconds(start)) },
  { key: "tokens", header: t("starts.tokens"), accessor: (start) => format.number(start.tokens) },
  { key: "link", header: t("starts.link"), accessor: (start) => <StartLink start={start} projectId={projectId} /> },
];

const StartsTable = ({ schedule }: Readonly<{ schedule: ScheduleSummary }>) => {
  const { t } = useTranslation(NAMESPACES.schedules);
  const format = useFormat();
  const starts = useScheduleStarts(schedule);
  const columns = useMemo(() => startColumnsOf(t, format, schedule.projectId), [t, format, schedule.projectId]);
  return (
    <QueryState isPending={starts.isPending} error={starts.error} hasData={starts.data !== undefined} onRetry={() => void starts.refetch()}>
      {(starts.data?.starts.length ?? 0) === 0 ? (
        <Text size="sm" c="dimmed">
          {t("starts.none")}
        </Text>
      ) : (
        <CatalogTable<ScheduleStart>
          tableId={`schedule-starts-${scheduleKeyOf(schedule).replace("/", "-")}`}
          label={t("starts.title")}
          rows={[...(starts.data?.starts ?? [])].sort((left, right) => Date.parse(right.started) - Date.parse(left.started))}
          rowKey={(start) => start.id}
          columns={columns}
          toolsIn="list"
        />
      )}
    </QueryState>
  );
};

/** What a schedule is, as the person set it: where it belongs, what it does, how often, when next, and on which agent. */
const ScheduleFacts = ({ schedule, where }: Readonly<{ schedule: ScheduleSummary; where: string }>) => {
  const { t } = useTranslation(NAMESPACES.schedules);
  const format = useFormat();
  const agent = [schedule.host, schedule.model, schedule.effort].filter((part) => part !== null && part !== "").join(" · ");
  const facts = [
    { label: t("columns.where"), value: where },
    { label: t("columns.kind"), value: kindText(t, schedule) },
    { label: t("columns.repeats"), value: t(`cadence.${schedule.cadence}`) },
    { label: t("columns.next"), value: nextDueText(t, format, schedule) },
    { label: t("columns.agent"), value: agent === "" ? t("defaultAgent") : agent },
  ];
  return (
    <SimpleGrid cols={{ base: 1, sm: 2 }} spacing="xs" data-testid="schedule-facts">
      {facts.map((fact) => (
        <Stack key={fact.label} gap={0}>
          <Text size="xs" c="dimmed">
            {fact.label}
          </Text>
          <Text size="sm">{fact.value}</Text>
        </Stack>
      ))}
    </SimpleGrid>
  );
};

/** A schedule's facts, what can be done with it, and its last starts. */
const ScheduleDetails = ({ schedule, where, onClose }: Readonly<{ schedule: ScheduleSummary; where: string; onClose: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.schedules);
  const { call, error, busy } = useClick();
  const [started, setStarted] = useState(false);
  const key = scheduleKeyOf(schedule);
  return (
    <Stack gap="md">
      <ScheduleFacts schedule={schedule} where={where} />
      <Group gap="xs">
        <Button
          size="xs"
          loading={busy !== null}
          disabled={schedule.running}
          onClick={() => {
            setStarted(false);
            call("schedule.run", { schedule: key }, () => { setStarted(true); });
          }}
        >
          {t("actions.runNow")}
        </Button>
        <Button size="xs" variant="light" loading={busy !== null} onClick={() => { call(schedule.active ? "schedule.pause" : "schedule.resume", { schedule: key }); }}>
          {schedule.active ? t("actions.pause") : t("actions.resume")}
        </Button>
        <ConfirmButton size="xs" variant="light" label={t("actions.remove")} title={t("actions.removeTitle", { name: schedule.name })} body={t("actions.removeBody")} onConfirm={() => { call("schedule.remove", { schedule: key }, onClose); }} />
        {started && (
          <Text size="xs" c="teal" role="status">
            {t("actions.started")}
          </Text>
        )}
      </Group>
      {error !== null && <StateView state={{ kind: "failed", message: error }} />}
      <Title order={3} size="h5">
        {t("starts.title")}
      </Title>
      <StartsTable schedule={schedule} />
    </Stack>
  );
};

const ScheduleDialog = ({ schedule, where, onClose }: Readonly<{ schedule: ScheduleSummary | null; where: string; onClose: () => void }>) => {
  if (schedule === null) return <Dialog opened={false} onClose={onClose} />;
  return (
    <Dialog opened onClose={onClose} size="xl" title={schedule.name}>
      {/* Keyed, so what was said about one schedule is never shown on another. */}
      <ScheduleDetails key={scheduleKeyOf(schedule)} schedule={schedule} where={where} onClose={onClose} />
    </Dialog>
  );
};

const SCHEDULE_STATE_COLORS = { running: "blue", active: "teal", paused: "gray" } as const;

const SCHEDULE_STATES = ["running", "active", "paused"] as const satisfies readonly (keyof typeof SCHEDULE_STATE_COLORS)[];

const scheduleStateOf = (schedule: ScheduleSummary): keyof typeof SCHEDULE_STATE_COLORS => {
  if (schedule.running) return "running";
  return schedule.active ? "active" : "paused";
};

const nextDueText = (t: SchedulesT, format: Format, schedule: ScheduleSummary): string => {
  if (schedule.nextDue !== null) return format.dateTime(schedule.nextDue);
  return schedule.active ? t("noNext") : t("whenResumed");
};

const ScheduleState = ({ schedule }: Readonly<{ schedule: ScheduleSummary }>) => {
  const { t } = useTranslation(NAMESPACES.schedules);
  const state = scheduleStateOf(schedule);
  return (
    <Badge variant="light" color={SCHEDULE_STATE_COLORS[state]} data-testid="schedule-state">
      {t(`state.${state}`)}
    </Badge>
  );
};

/** One schedule as a card: its name and state, where it runs, how often, and when it runs next. */
const ScheduleCard = ({ schedule, where }: Readonly<{ schedule: ScheduleSummary; where: string }>) => {
  const { t } = useTranslation(NAMESPACES.schedules);
  const format = useFormat();
  return (
    <Stack gap="xs" data-testid="schedule-card">
      <Group justify="space-between" wrap="nowrap" align="flex-start">
        <CardTitle fw={600} lineClamp={2}>
          {schedule.name}
        </CardTitle>
        <ScheduleState schedule={schedule} />
      </Group>
      <Group gap={6} c="dimmed" wrap="nowrap">
        <IconFolder size={14} style={{ flex: "none" }} />
        <Text size="sm" truncate>
          {where}
        </Text>
      </Group>
      <Group justify="space-between" c="dimmed" wrap="nowrap">
        <Group gap={6} wrap="nowrap">
          <IconCalendarRepeat size={14} />
          <Text size="xs">
            {t(`cadence.${schedule.cadence}`)} · {kindText(t, schedule)}
          </Text>
        </Group>
        <Group gap={6} wrap="nowrap">
          <IconClock size={14} />
          <Text size="xs">{nextDueText(t, format, schedule)}</Text>
        </Group>
      </Group>
    </Stack>
  );
};

/** What a schedule does each time, with a cleanup's mode. */
const kindText = (t: SchedulesT, schedule: ScheduleSummary): string => {
  if (schedule.kind !== "clean") return t(`kind.${schedule.kind}`);
  return t(schedule.clean === "apply" ? "kind.cleanApply" : "kind.cleanPreview");
};

const scheduleColumnsOf = (t: SchedulesT, format: Format, projectName: (schedule: ScheduleSummary) => string): ColumnInput<ScheduleSummary>[] => [
  { key: "name", header: t("columns.name"), sortable: true },
  { key: "where", header: t("columns.where"), sortable: true, sortValue: projectName, accessor: projectName },
  { key: "kind", header: t("columns.kind"), accessor: (schedule) => kindText(t, schedule) },
  { key: "cadence", header: t("columns.repeats"), accessor: (schedule) => t(`cadence.${schedule.cadence}`) },
  { key: "nextDue", header: t("columns.next"), sortable: true, sortValue: (schedule) => schedule.nextDue ?? "9999", accessor: (schedule) => nextDueText(t, format, schedule) },
  {
    key: "state",
    header: t("columns.state"),
    sortable: true,
    sortValue: scheduleStateOf,
    filter: { type: "select", external: true, options: SCHEDULE_STATES.map((state) => ({ value: state, label: t(`state.${state}`) })), getValue: scheduleStateOf },
    accessor: (schedule) => <ScheduleState schedule={schedule} />,
  },
];

/** Every schedule, the person's and each project's, with when it runs next and how its starts ended. */
export const SchedulesPage = () => {
  const { t } = useTranslation(NAMESPACES.schedules);
  const format = useFormat();
  const schedules = useSchedules();
  const projects = useProjects();
  const queryClient = useQueryClient();
  const [params, setParams] = useSearchParams();
  const presetProject = params.get(SCHEDULE_PRESET_PARAMS.project);
  const presetPlan = params.get(SCHEDULE_PRESET_PARAMS.plan);
  const preset = presetProject !== null && presetPlan !== null ? { projectId: presetProject, plan: presetPlan } : null;
  const [adding, setAdding] = useState(preset !== null);
  useReturnFocus(adding);
  const [openKey, setOpenKey] = useState<string | null>(null);
  const list = schedules.data?.schedules ?? [];
  const keys = list.map(scheduleKeyOf);
  const readyIds = readyProjects(projects.data).map((project) => project.id);
  const projectList = projects.data?.projects;
  const projectName = useCallback(
    (schedule: ScheduleSummary) => (schedule.projectId === null ? t("person") : (projectList?.find((project) => project.id === schedule.projectId)?.name ?? schedule.projectPath ?? "")),
    [t, projectList],
  );
  const scheduleCard = useCallback((schedule: ScheduleSummary) => <ScheduleCard schedule={schedule} where={projectName(schedule)} />, [projectName]);
  const refresh = () => void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.schedules });
  const find = (key: unknown) => {
    const schedule = list.find((candidate) => scheduleKeyOf(candidate) === key);
    if (schedule === undefined) throw new Error(`no schedule ${String(key)}`);
    return schedule;
  };
  const scheduleArgument = (description: string) => ({
    type: "object" as const,
    properties: { schedule: { type: "string" as const, enum: enumOf(keys), description } },
    required: ["schedule"],
    additionalProperties: false as const,
  });
  const act = (verb: "pause" | "resume" | "remove" | "run") => async (args: Readonly<Record<string, unknown>>) => {
    const result = await actOnSchedule(verb, find(args.schedule));
    refresh();
    return result;
  };

  useAction(
    () => ({
      descriptor: {
        key: "schedule.add",
        kind: ACTION_KINDS.write,
        description:
          "Add a schedule. Leave projectId empty for one that belongs to the person rather than a project. Give a prompt, or for a project schedule a plan, or clean (preview or apply) to run Cleaner with no agent, no prompt and no plan. minutes and hours take every; the others take time (HH:MM); weekly takes weekdays, monthly monthday, once date (YYYY-MM-DD).",
        arguments: {
          type: "object",
          properties: {
            name: { type: "string", description: "What the schedule is called." },
            cadence: { type: "string", enum: [...CADENCES], description: "How often it runs." },
            projectId: { type: "string", enum: [PERSON, ...readyIds], description: "The project it belongs to, or empty for the person." },
            every: { type: "number", minimum: 1, description: "For minutes or hours: how many between starts." },
            time: { type: "string", description: "The local time it runs, HH:MM." },
            weekdays: { type: "string", description: `For weekly: the days, comma-separated, from ${WEEKDAYS.join(", ")}.` },
            monthday: { type: "number", minimum: 1, maximum: 31, description: "For monthly: the day of the month." },
            date: { type: "string", description: "For once: the day, YYYY-MM-DD." },
            prompt: { type: "string", description: "What the agent does each time." },
            plan: { type: "string", description: "For a project schedule: the plan it starts as a shift." },
            clean: { type: "string", enum: ["", ...CLEAN_MODES], description: "For a project schedule: run Cleaner, recording what it finds (preview) or removing it (apply)." },
            skill: { type: "string", description: "A skill it works with." },
            context: { type: "string", description: "Background it starts with." },
            host: { type: "string", description: "The agent that runs it." },
            model: { type: "string", description: "The agent's model." },
            effort: { type: "string", description: "The model's effort." },
            access: { type: "string", enum: ["", ...Object.values(SCHEDULE_ACCESS)], description: "For a prompt: what its agent may reach with no one to answer it. project works in the project and its git history and never asks, and what reaches past them, the network included, is refused; full lifts the sandbox." },
            overlap: { type: "string", enum: ["", ...OVERLAPS], description: "If it is still running when the next time comes." },
            missed: { type: "string", enum: ["", ...MISSED], description: "If a time passes while the app is closed." },
            limit: { type: "number", minimum: 1, description: "The longest one start may take, in minutes." },
            timezone: { type: "string", description: "The time zone its times are in." },
          },
          required: ["name", "cadence"],
          additionalProperties: false,
        },
      },
      run: async (args) => {
        const { target, fields } = requestOf(args);
        const result = await addSchedule(target, fields);
        refresh();
        return result;
      },
    }),
    [readyIds.join("|")],
  );

  useAction(
    () => ({
      descriptor: { key: "schedule.open", kind: ACTION_KINDS.navigate, description: "Open a schedule: its last starts, and running it now, pausing or removing it.", arguments: scheduleArgument("The schedule.") },
      isAvailable: () => keys.length > 0,
      run: (args) => { setOpenKey(scheduleKeyOf(find(args.schedule))); },
    }),
    [keys.join("|")],
  );
  useAction(
    () => ({
      descriptor: { key: "schedule.run", kind: ACTION_KINDS.write, description: "Run a schedule now, once, outside its times.", arguments: scheduleArgument("The schedule.") },
      isAvailable: () => keys.length > 0,
      run: act("run"),
    }),
    [keys.join("|")],
  );
  useAction(
    () => ({
      descriptor: { key: "schedule.pause", kind: ACTION_KINDS.write, description: "Pause a schedule until it is resumed.", arguments: scheduleArgument("The schedule.") },
      isAvailable: () => list.some((schedule) => schedule.active),
      run: act("pause"),
    }),
    [keys.join("|"), list.map((schedule) => schedule.active).join("|")],
  );
  useAction(
    () => ({
      descriptor: { key: "schedule.resume", kind: ACTION_KINDS.write, description: "Resume a paused schedule.", arguments: scheduleArgument("The schedule.") },
      isAvailable: () => list.some((schedule) => !schedule.active),
      run: act("resume"),
    }),
    [keys.join("|"), list.map((schedule) => schedule.active).join("|")],
  );
  useAction(
    () => ({
      descriptor: { key: "schedule.remove", kind: ACTION_KINDS.destructive, description: "Remove a schedule and the record of its starts.", arguments: scheduleArgument("The schedule.") },
      isAvailable: () => keys.length > 0,
      run: act("remove"),
    }),
    [keys.join("|")],
  );

  const opened = list.find((schedule) => scheduleKeyOf(schedule) === openKey) ?? null;
  return (
    <Stack gap="lg">
      <PageHeading name={t("table")} />
      <PagePrimary label={t("add")} onClick={() => { setAdding(true); }} />
      {(schedules.data?.problems.length ?? 0) > 0 && (
        <Alert color="orange" variant="light">
          <Text size="sm">{t("problems")}</Text>
          {schedules.data?.problems.map((problem) => (
            <Text key={problem.file} size="xs" ff="monospace" dir="ltr">
              {problem.file}: {problem.reason}
            </Text>
          ))}
        </Alert>
      )}
      <Text size="sm" c="dimmed">
        {t("onlyWhileOpen")}
      </Text>
      <QueryState isPending={schedules.isPending} error={schedules.error} hasData={schedules.data !== undefined} onRetry={() => void schedules.refetch()}>
        {list.length === 0 ? (
          <StateView state={{ kind: "empty", message: t("empty"), action: { label: t("add"), onClick: () => { setAdding(true); } } }} />
        ) : (
          <CatalogTable<ScheduleSummary>
            tableId="schedules"
            label={t("table")}
            rows={list}
            rowKey={scheduleKeyOf}
            onRowClick={(schedule) => { setOpenKey(scheduleKeyOf(schedule)); }}
            columns={scheduleColumnsOf(t, format, projectName)}
            card={scheduleCard}
          />
        )}
      </QueryState>
      {/* Mounted only while open, so each new schedule starts from an empty form. */}
      {adding && (
        <AddScheduleDialog
          opened
          preset={preset}
          onClose={() => {
            setAdding(false);
            if (preset !== null) setParams({}, { replace: true });
          }}
        />
      )}
      <ScheduleDialog schedule={opened} where={opened === null ? "" : projectName(opened)} onClose={() => { setOpenKey(null); }} />
    </Stack>
  );
};
