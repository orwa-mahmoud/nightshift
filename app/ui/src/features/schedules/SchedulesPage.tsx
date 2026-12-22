import { ConfirmButton } from "@shared/ui/ConfirmButton";
import type { ScheduleSummary } from "@contracts/schedules";
import { CADENCES, WEEKDAYS, SCHEDULE_ACCESS } from "@contracts/schedules";
import { ACTION_KINDS, type ArgumentField, NO_ARGUMENTS } from "@contracts/catalog";
import { NAMESPACES, QUERY_KEYS } from "@core/constants";
import { Alert, Anchor, Badge, Button, Group, SimpleGrid, Stack, Text, Title } from "@mantine/core";
import { useAgentsOverview } from "@shared/agents/use-agents";
import { noted, useSeatAsked } from "@shared/agents/use-seat-asked";
import { useSeatName } from "@shared/agents/use-seat-name";
import { type SeatParts, seatOfParts } from "@shared/agents/use-seat-offer";
import { Dialog } from "@shared/ui/Dialog";
import { useAction } from "@shared/catalog/context";
import { useClick } from "@shared/catalog/use-click";
import { useFormat } from "@shared/format";
import { useViewParam } from "@shared/hooks/use-view-param";
import { useProjectNames } from "@shared/project-names";
import { readyProjects, useProjects } from "@shared/projects/use-projects";
import { CatalogTable } from "@shared/table/CatalogTable";
import { CardTitle } from "@shared/table/CardTitle";
import { useReturnFocus } from "@shared/hooks/use-return-focus";
import { InPageBar, PageHeading, PagePrimary } from "@shared/ui/PageActions";
import { ViewSwitch } from "@shared/ui/ViewSwitch";
import { IconCalendarRepeat, IconClock, IconFolder, IconHistory, IconPencil } from "@tabler/icons-react";
import { QueryState } from "@shared/ui/QueryState";
import { StateView } from "@shared/ui/StateView";
import { useQueryClient } from "@tanstack/react-query";
import type { ColumnInput } from "@adapttable/mantine";
import type { TFunction } from "i18next";
import { type ReactNode, useCallback, useState } from "react";
import { useTranslation } from "react-i18next";
import { useSearchParams } from "react-router";
import { actOnSchedule, addSchedule, changeSchedule, scheduleKeyOf, useSchedules } from "./api";
import { CLEAN_MODES, MISSED, OVERLAPS } from "@shared/schedules/choices";
import { SCHEDULE_PRESET_PARAMS } from "@shared/schedules/paths";
import { changesOf, PERSON, requestOf, ScheduleDialogForm } from "./ScheduleDialogForm";
import { isTimed, MONTH_DAY_MAX } from "./problems";
import { EveryRun, RunsOf } from "./runs";
import { whenText } from "./when";
import { zoneName } from "./zones";
import { enumOf, noneNamed, titled } from "@shared/catalog/arguments";

type SchedulesT = TFunction<typeof NAMESPACES.schedules>;
type Format = ReturnType<typeof useFormat>;

/** Lines of a prompt a schedule's dialog shows; the form that changes it holds the rest. */
const PROMPT_LINES = 6;

const Fact = ({ label, children }: Readonly<{ label: string; children: ReactNode }>) => (
  <Stack gap={0}>
    <Text size="xs" c="dimmed">
      {label}
    </Text>
    {children}
  </Stack>
);

/** The agent a schedule runs on, by the names the pickers show; what stands in for one it does not name. */
const useAgentText = () => {
  const { t } = useTranslation(NAMESPACES.schedules);
  const seatName = useSeatName();
  return ({ kind, host, model, effort }: ScheduleSummary): string => {
    const seat = seatOfParts({ host: host ?? "", model: model ?? "", effort: effort ?? "" });
    if (seat !== null) return seatName(seat);
    return [t(kind === "plan" ? "planAgent" : "defaultAgent"), model, effort].filter((part) => part !== null && part !== "").join(" · ");
  };
};

/** What a schedule is, as the person set it: where it belongs, what it does, how often, when next, and on which agent. */
const ScheduleFacts = ({ schedule, where }: Readonly<{ schedule: ScheduleSummary; where: string }>) => {
  const { t } = useTranslation(NAMESPACES.schedules);
  const format = useFormat();
  const agentText = useAgentText();
  const { plan, prompt, skill, timezone } = schedule.fields;
  const facts = [
    { label: t("columns.where"), value: where },
    { label: t("columns.kind"), value: kindText(t, schedule) },
    ...(schedule.kind === "plan" && plan !== null ? [{ label: t("form.planLabel"), value: plan }] : []),
    { label: t("columns.repeats"), value: whenText(t, format, schedule) },
    ...(timezone !== null && isTimed(schedule.cadence) ? [{ label: t("form.timezone"), value: zoneName(timezone) }] : []),
    { label: t("columns.next"), value: nextDueText(t, format, schedule) },
    // Cleaner runs with no agent.
    ...(schedule.kind === "clean" ? [] : [{ label: t("columns.agent"), value: agentText(schedule) }]),
    ...(schedule.kind === "prompt" && skill !== null ? [{ label: t("form.skill"), value: skill }] : []),
  ];
  return (
    <Stack gap="xs" data-testid="schedule-facts">
      <SimpleGrid cols={{ base: 1, sm: 2 }} spacing="xs">
        <Fact label={t("columns.state")}>
          <ScheduleState schedule={schedule} />
        </Fact>
        {facts.map((fact) => (
          <Fact key={fact.label} label={fact.label}>
            <Text size="sm" dir="auto" style={{ overflowWrap: "anywhere" }}>
              {fact.value}
            </Text>
          </Fact>
        ))}
      </SimpleGrid>
      {schedule.kind === "prompt" && prompt !== null && (
        <Fact label={t("form.promptLabel")}>
          <Text size="sm" dir="auto" lineClamp={PROMPT_LINES} style={{ overflowWrap: "anywhere", whiteSpace: "pre-wrap" }}>
            {prompt}
          </Text>
        </Fact>
      )}
    </Stack>
  );
};

/** A schedule's facts, what can be done with it, and its last runs. */
const ScheduleDetails = ({ schedule, where, onClose, onEdit, onEveryRun }: Readonly<{ schedule: ScheduleSummary; where: string; onClose: () => void; onEdit: () => void; onEveryRun: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.schedules);
  const { call, error, busy } = useClick();
  const [started, setStarted] = useState(false);
  const key = scheduleKeyOf(schedule);
  const pauses = schedule.active ? "schedule.pause" : "schedule.resume";
  return (
    <Stack gap="md">
      <ScheduleFacts schedule={schedule} where={where} />
      <Group gap="xs">
        <Button
          size="xs"
          loading={busy === "schedule.run"}
          disabled={schedule.running}
          onClick={() => {
            setStarted(false);
            call("schedule.run", { schedule: key }, () => { setStarted(true); });
          }}
        >
          {t("actions.runNow")}
        </Button>
        <Button size="xs" variant="light" loading={busy === pauses} onClick={() => { call(pauses, { schedule: key }); }}>
          {schedule.active ? t("actions.pause") : t("actions.resume")}
        </Button>
        <Button size="xs" variant="light" leftSection={<IconPencil size={14} />} onClick={onEdit}>
          {t("actions.edit")}
        </Button>
        <ConfirmButton size="xs" variant="light" label={t("actions.remove")} title={t("actions.removeTitle", { name: schedule.name })} body={t("actions.removeBody")} onConfirm={() => { call("schedule.remove", { schedule: key }, onClose); }} />
        {started && (
          <Text size="xs" c="teal" role="status">
            {t("actions.started")}
          </Text>
        )}
      </Group>
      {error !== null && <StateView state={{ kind: "failed", message: error }} />}
      <Group justify="space-between">
        <Title order={3} size="h5">
          {t("starts.title")}
        </Title>
        <Anchor component="button" type="button" size="sm" onClick={onEveryRun}>
          {t("runs.all")}
        </Anchor>
      </Group>
      <RunsOf schedule={schedule} onLeave={onClose} />
    </Stack>
  );
};

const ScheduleDialog = ({ schedule, where, onClose, onEdit, onEveryRun }: Readonly<{ schedule: ScheduleSummary | null; where: string; onClose: () => void; onEdit: () => void; onEveryRun: () => void }>) => {
  if (schedule === null) return <Dialog opened={false} onClose={onClose} />;
  return (
    <Dialog opened onClose={onClose} size="xl" title={schedule.name}>
      {/* Keyed, so what was said about one schedule is never shown on another. */}
      <ScheduleDetails key={scheduleKeyOf(schedule)} schedule={schedule} where={where} onClose={onClose} onEdit={onEdit} onEveryRun={onEveryRun} />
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
            {whenText(t, format, schedule)} · {kindText(t, schedule)}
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
  { key: "cadence", header: t("columns.repeats"), accessor: (schedule) => whenText(t, format, schedule) },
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

/** What an agent sets on a schedule, by field, with the values that fit; adding one and changing one take the same. */
const fieldArgumentsOf = (hosts: readonly string[]): Readonly<Record<string, ArgumentField>> => ({
  name: { type: "string", description: "What the schedule is called." },
  cadence: { type: "string", enum: [...CADENCES], description: "How often it runs." },
  every: { type: "number", minimum: 1, description: "For minutes or hours: how many between runs." },
  time: { type: "string", description: "The time of day it runs, HH:MM." },
  weekdays: { type: "string", description: `For weekly: the days, comma-separated, from ${WEEKDAYS.join(", ")}.` },
  monthday: { type: "number", minimum: 1, maximum: MONTH_DAY_MAX, description: "For monthly: the day of the month. A shorter month runs it on its last day." },
  date: { type: "string", description: "For once: the day, YYYY-MM-DD." },
  prompt: { type: "string", description: "What the agent does each time." },
  plan: { type: "string", description: "For a project schedule: the waiting plan it starts as a shift, by name." },
  clean: { type: "string", enum: ["", ...CLEAN_MODES], description: "For a project schedule: run Cleaner, recording what it finds (preview) or removing it (apply)." },
  skill: { type: "string", description: "For a prompt: a skill to follow, by its name in the person's library, or one the agent has itself." },
  context: { type: "string", description: "For a prompt: background it starts with." },
  host: { type: "string", description: `The agent that runs it. The agents are: ${hosts.join(", ")}. host/connection names another connection than the agent's default. Empty runs a prompt on the schedule default and a plan on its own Coordinator.` },
  model: { type: "string", description: "A model of the agent, by its id; it needs host. The answer says when the agent does not list it, which may still run." },
  effort: { type: "string", description: "An effort the model takes, such as low or high; it needs host." },
  access: { type: "string", enum: ["", ...Object.values(SCHEDULE_ACCESS)], description: "For a prompt: what its agent may reach with no one to answer it. project works in the project and its git history and never asks, and what reaches past them, the network included, is refused; full lifts the sandbox." },
  overlap: { type: "string", enum: ["", ...OVERLAPS], description: "For a prompt: what happens when it is still running as the next time comes." },
  missed: { type: "string", enum: ["", ...MISSED], description: "If a time passes while the app is closed." },
  limit: { type: "number", minimum: 1, description: "For a prompt: the longest one run may take, in minutes." },
  timezone: { type: "string", description: "The time zone its times are in, by its IANA name such as Europe/Berlin. Empty is the computer's own." },
});

/** What the page shows: the schedules set up, or every run they had. */
const VIEWS = ["schedules", "runs"] as const;

/** Every schedule, the person's and each project's, with when it runs next, and in its own view every run of them all. */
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
  const [editing, setEditing] = useState<ScheduleSummary | null>(null);
  useReturnFocus(editing !== null);
  const [view, show] = useViewParam<(typeof VIEWS)[number]>("view", VIEWS);
  const hosts = useAgentsOverview().data?.hosts ?? [];
  const fieldArguments = fieldArgumentsOf(hosts);
  const list = schedules.data?.schedules ?? [];
  const keys = list.map(scheduleKeyOf);
  const readyIds = readyProjects(projects.data).map((project) => project.id);
  const projectNames = useProjectNames();
  const projectName = useCallback(
    (schedule: Pick<ScheduleSummary, "projectId"> & Partial<Pick<ScheduleSummary, "projectPath">>) => (schedule.projectId === null ? t("person") : (projectNames.get(schedule.projectId) ?? schedule.projectPath ?? "")),
    [t, projectNames],
  );
  const scheduleCard = useCallback((schedule: ScheduleSummary) => <ScheduleCard schedule={schedule} where={projectName(schedule)} />, [projectName]);
  const refresh = () => void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.schedules });
  const find = (key: unknown) => {
    const schedule = list.find((candidate) => scheduleKeyOf(candidate) === key);
    if (schedule === undefined) throw noneNamed("schedule", String(key), list.map((each) => titled(scheduleKeyOf(each), each.name)));
    return schedule;
  };
  const shiftSeat = useSeatAsked("shift");
  const chatSeat = useSeatAsked("chat");
  /** Checks the agent, the model and the effort a call gives a schedule: what to tell it of a model that agent does not list. Those it `has` already stay as they are. */
  const seatNote = (args: Readonly<Record<string, unknown>>, has?: ScheduleSummary): string | null => {
    const kept: SeatParts = { host: has?.host ?? "", model: has?.model ?? "", effort: has?.effort ?? "" };
    const part = (name: keyof SeatParts): string => {
      const said = args[name];
      return typeof said === "string" ? said.trim() : kept[name];
    };
    const asked: SeatParts = { host: part("host"), model: part("model"), effort: part("effort") };
    const seat = seatOfParts(asked);
    if (seat === null || (asked.host === kept.host && asked.model === kept.model && asked.effort === kept.effort)) return null;
    const startsPlan = typeof args.plan === "string" ? args.plan !== "" : has?.kind === "plan";
    return (startsPlan ? shiftSeat(seat) : chatSeat(seat)).note;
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
            projectId: { type: "string", enum: [PERSON, ...readyIds], description: "The project it belongs to, or empty for the person." },
            ...fieldArguments,
          },
          required: ["name", "cadence"],
          additionalProperties: false,
        },
      },
      run: async (args) => {
        const { target, fields } = requestOf(args);
        const note = seatNote(args);
        const result = await addSchedule(target, fields);
        refresh();
        return { ...result, ...noted([note]) };
      },
    }),
    [readyIds.join("|"), hosts.join("|"), shiftSeat, chatSeat],
  );

  useAction(
    () => ({
      descriptor: {
        key: "schedule.change",
        kind: ACTION_KINDS.write,
        description: "Change a schedule: its name, its times, what it does or the agent it runs on, by the fields of schedule.add. A field left out stays, and an empty text takes its value off. Its past runs stay. It cannot move to another project.",
        arguments: NO_ARGUMENTS,
        jsonSchema: {
          type: "object",
          properties: {
            schedule: { type: "string", enum: enumOf(keys), description: "The schedule." },
            // A number is taken off by an empty text, as every other field is.
            ...Object.fromEntries(Object.entries(fieldArguments).map(([field, argument]) => [field, argument.type === "number" ? { ...argument, type: ["number", "string"] } : argument])),
          },
          required: ["schedule"],
          additionalProperties: false,
        },
      },
      isAvailable: () => keys.length > 0,
      run: async (args) => {
        const schedule = find(args.schedule);
        const note = seatNote(args, schedule);
        const result = await changeSchedule(schedule, changesOf(args));
        refresh();
        return { ...result, ...noted([note]) };
      },
    }),
    [keys.join("|"), list.map((schedule) => JSON.stringify([schedule.name, schedule.kind, schedule.host, schedule.model, schedule.effort])).join("|"), hosts.join("|"), shiftSeat, chatSeat],
  );
  useAction(
    () => ({
      descriptor: { key: "schedule.open", kind: ACTION_KINDS.navigate, description: "Open a schedule: its last runs, and running it now, changing, pausing or removing it.", arguments: scheduleArgument("The schedule.") },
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
      descriptor: { key: "schedule.remove", kind: ACTION_KINDS.destructive, description: "Remove a schedule and the record of its runs.", arguments: scheduleArgument("The schedule.") },
      isAvailable: () => keys.length > 0,
      run: act("remove"),
    }),
    [keys.join("|")],
  );

  const opened = list.find((schedule) => scheduleKeyOf(schedule) === openKey) ?? null;
  return (
    <Stack gap="lg">
      <PageHeading name={t("table")} />
      <InPageBar slot="sections">
        <ViewSwitch inBar label={t("table")} value={view} onChange={show} options={VIEWS.map((value) => ({ value, label: t(`tabs.${value}`), icon: value === "runs" ? <IconHistory size={16} /> : <IconCalendarRepeat size={16} /> }))} />
      </InPageBar>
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
      {view === "runs" && <EveryRun whereOf={projectName} onOpen={setOpenKey} />}
      {view === "schedules" && (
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
      )}
      {/* Mounted only while open, so each new schedule starts from an empty form. */}
      {adding && (
        <ScheduleDialogForm
          opened
          preset={preset}
          onClose={() => {
            setAdding(false);
            if (preset !== null) setParams({}, { replace: true });
          }}
        />
      )}
      {editing !== null && <ScheduleDialogForm opened schedule={editing} onClose={() => { setEditing(null); }} />}
      <ScheduleDialog
        schedule={opened}
        where={opened === null ? "" : projectName(opened)}
        onClose={() => { setOpenKey(null); }}
        onEdit={() => { setEditing(opened); setOpenKey(null); }}
        onEveryRun={() => { setOpenKey(null); show("runs"); }}
      />
    </Stack>
  );
};
