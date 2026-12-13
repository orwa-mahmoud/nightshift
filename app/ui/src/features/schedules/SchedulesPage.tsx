import type { Cadence, ScheduleFields, ScheduleRunSummary, ScheduleSummary, ScheduleTarget } from "@contracts/schedules";
import { CADENCES, RUN_OUTCOMES, SCHEDULE_SCOPES, WEEKDAYS } from "@contracts/schedules";
import type { AgentInfo, EffortSupport } from "@contracts/agents";
import { EFFORT_SUPPORT, seatOf, seatText } from "@contracts/agents";
import { ACTION_KINDS } from "@contracts/catalog";
import { PROJECT_STATES } from "@contracts/projects";
import { NAMESPACES, QUERY_KEYS } from "@core/constants";
import { Alert, Anchor, Autocomplete, Badge, Button, Chip, Collapse, Drawer, Group, Modal, NumberInput, SegmentedControl, Select, Stack, Text, Textarea, TextInput, Title } from "@mantine/core";
import { isSetUp, useAgents } from "@shared/agents/use-agents";
import { useModelPreferences } from "@shared/settings/use-settings";
import { ModelFlag } from "@shared/agents/ModelFlag";
import { pickable } from "@shared/agents/model-choices";
import { MODEL_ROLES, modelConnectionKey } from "@contracts/settings";
import { ApiError } from "@shared/api/client";
import { clickCall, useAction, useCatalog } from "@shared/catalog/context";
import { useFormat } from "@shared/format";
import { usePlans } from "@shared/plans/use-plans";
import { projectRunPath } from "@shared/project-tabs";
import { useProjects } from "@shared/projects/use-projects";
import { CatalogTable } from "@shared/table/CatalogTable";
import { CardTitle } from "@shared/table/CardTitle";
import { PageAction, PageHeading } from "@shared/ui/PageActions";
import { IconCalendarRepeat, IconClock, IconFolder, IconPlus } from "@tabler/icons-react";
import { QueryState } from "@shared/ui/QueryState";
import { StateView } from "@shared/ui/StateView";
import { useQueryClient } from "@tanstack/react-query";
import type { ColumnInput } from "@adapttable/mantine";
import type { TFunction } from "i18next";
import { type ReactNode, useCallback, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { Link, useSearchParams } from "react-router";
import { actOnSchedule, addSchedule, scheduleKeyOf, useScheduleRuns, useSchedules } from "./api";
import { SCHEDULE_PRESET_PARAMS } from "@shared/schedules/paths";
import { useReceiptProblem } from "@shared/catalog/receipt-problem";

const OVERLAPS = ["skip", "queue"] as const;
/** What a cleanup schedule does each time: preview records what Cleaner finds, apply removes it. */
const CLEAN_MODES = ["preview", "apply"] as const;
type CleanMode = (typeof CLEAN_MODES)[number];
type Kind = ScheduleSummary["kind"];
type SchedulesT = TFunction<typeof NAMESPACES.schedules>;
type Format = ReturnType<typeof useFormat>;
const MISSED = ["run", "skip"] as const;
const PERSON = "";
const OUTCOME_COLORS: Readonly<Record<string, string>> = {
  [RUN_OUTCOMES.done]: "teal",
  [RUN_OUTCOMES.stopped]: "orange",
  [RUN_OUTCOMES.skipped]: "gray",
  [RUN_OUTCOMES.missed]: "orange",
  [RUN_OUTCOMES.failed]: "red",
};
const MS_PER_SECOND = 1000;

/** The text fields of `schedule.add`, which the form and an agent fill alike. */
const TEXT_FIELDS = ["name", "time", "date", "prompt", "plan", "skill", "context", "host", "model", "effort", "timezone"] as const;
const NUMBER_FIELDS = ["every", "monthday", "limit"] as const;

const filledText = (value: unknown): string | undefined => (typeof value === "string" && value.trim() !== "" ? value.trim() : undefined);

/** The schedule's own fields from a `schedule.add` call; empty values are left out. */
const fieldsOf = (args: Readonly<Record<string, unknown>>): Record<string, unknown> => {
  const fields: Record<string, unknown> = { cadence: args.cadence };
  for (const name of TEXT_FIELDS) {
    const value = filledText(args[name]);
    if (value !== undefined) fields[name] = value;
  }
  for (const name of NUMBER_FIELDS) {
    const value = args[name];
    if (typeof value === "number" && Number.isFinite(value)) fields[name] = value;
  }
  const weekdays = filledText(args.weekdays);
  if (weekdays !== undefined) fields.weekdays = weekdays.split(",").map((day) => day.trim());
  for (const name of ["overlap", "missed", "clean"] as const) if (typeof args[name] === "string" && args[name] !== "") fields[name] = args[name];
  return fields;
};

/** A `schedule.add` call's arguments as the server's target and fields. */
const requestOf = (args: Readonly<Record<string, unknown>>): { target: ScheduleTarget; fields: ScheduleFields } => {
  const projectId = typeof args.projectId === "string" ? args.projectId : PERSON;
  return { target: projectId === PERSON ? { scope: SCHEDULE_SCOPES.person } : { scope: SCHEDULE_SCOPES.project, projectId }, fields: fieldsOf(args) };
};

const useFailure = () => {
  const { t } = useTranslation();
  return (cause: unknown) => (cause instanceof ApiError ? t(`errors.${cause.code}`) : String(cause));
};

/** Runs a click through the catalog and keeps its outcome for the part of the screen that made it. */
const useClick = () => {
  const catalog = useCatalog();
  const problemOf = useReceiptProblem();
  const failure = useFailure();
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const call = (key: string, args: Record<string, unknown>, onDone?: () => void) => {
    setError(null);
    setBusy(true);
    catalog
      .execute(clickCall(key, args))
      .then(
        (receipt) => {
          if (receipt.status === "executed") onDone?.();
          else setError(problemOf(receipt));
        },
        (cause: unknown) => { setError(failure(cause)); },
      )
      .finally(() => { setBusy(false); });
  };
  return { call, error, busy };
};

const Field = ({ label, children }: Readonly<{ label: string; children: ReactNode }>) => (
  <Stack gap={4}>
    <Text size="sm" fw={500}>
      {label}
    </Text>
    {children}
  </Stack>
);

/** The plan a schedule starts; only a project has plans to choose from. */
const PlanChoice = ({ plans, plan, onChange }: Readonly<{ plans: readonly string[] | null; plan: string | null; onChange: (plan: string | null) => void }>) => {
  const { t } = useTranslation(NAMESPACES.schedules);
  if (plans === null) {
    return (
      <Text size="sm" c="dimmed">
        {t("form.planOnlyProject")}
      </Text>
    );
  }
  return <Select label={t("form.planLabel")} data={[...plans]} value={plan} onChange={onChange} searchable />;
};

/** The note under the effort field where the agent takes no level of its own: it has none, or it reads it from the model. */
const EFFORT_NOTES: Readonly<Partial<Record<EffortSupport, "form.effortNone" | "form.effortInModel">>> = {
  [EFFORT_SUPPORT.none]: "form.effortNone",
  [EFFORT_SUPPORT.model]: "form.effortInModel",
};

/** How the agent takes an effort level for this kind of schedule: a plan's workers or a prompt's conversation. */
const effortSupportOf = (agent: AgentInfo, plan: boolean): EffortSupport => (plan ? agent.capabilities.workerEffort : agent.capabilities.chatEffort);

/**
 * The agent a schedule runs on, with its model and effort. Each takes what the agents list and
 * anything typed: an agent as `host` or `host/connection`, a model the agent did not list, a level
 * of its own. Left empty, the schedule runs on the schedule default. What the agent cannot apply to
 * this kind of schedule is said under the field, before the schedule is saved.
 */
const SeatFields = ({ plan, seat, onChange }: Readonly<{ plan: boolean; seat: { host: string; model: string; effort: string }; onChange: (change: Partial<{ host: string; model: string; effort: string }>) => void }>) => {
  const { t } = useTranslation(NAMESPACES.schedules);
  const { agents, overview } = useAgents();
  const fits = agents.filter((agent) => (plan ? agent.capabilities.worker : agent.capabilities.chat));
  const named = seatOf(seat.host);
  const agent = agents.find((candidate) => candidate.host === named?.host);
  const connection = agent?.connections.find((candidate) => candidate.id === (named?.connection ?? agent.defaultConnection));
  const preferences = useModelPreferences();
  // A scheduled plan picks for the coordinator, a scheduled prompt for a conversation: each in the person's order.
  const models = agent === undefined || connection === undefined ? [] : pickable(connection.models, preferences, modelConnectionKey(agent.host, connection.id), { role: plan ? MODEL_ROLES.coordinator : MODEL_ROLES.chat }, [seat.model]);
  const efforts = [...new Set((models.find((model) => model.id === seat.model)?.efforts ?? models.flatMap((model) => model.efforts)))];
  const noteKey = agent === undefined ? undefined : EFFORT_NOTES[effortSupportOf(agent, plan)];
  const cannot = agent !== undefined && !(plan ? agent.capabilities.worker : agent.capabilities.chat);
  const effortNote = noteKey === undefined ? undefined : t(noteKey, { agent: agent?.title ?? "" });
  const noSeatKey = plan ? "form.hostNoWorker" : "form.hostNoChat";
  return (
    <>
      <Autocomplete
        label={t("form.host")}
        description={overview.data?.scheduleDefault == null ? t("form.hostDefaultInstalled") : t("form.hostDefault", { seat: overview.data.scheduleDefault })}
        error={cannot ? t(noSeatKey, { agent: agent.title }) : undefined}
        data={fits.flatMap((candidate) => candidate.connections.filter(isSetUp).map((entry) => seatText(entry.id === candidate.defaultConnection ? { host: candidate.host } : { host: candidate.host, connection: entry.id })))}
        value={seat.host}
        onChange={(host) => { onChange({ host }); }}
        dir="ltr"
      />
      <Autocomplete label={t("form.model")} data={models.map((model) => model.id)} value={seat.model} onChange={(model) => { onChange({ model }); }} dir="ltr" />
      <ModelFlag seat={named === null || seat.model === "" ? null : { ...named, model: seat.model }} />
      <Autocomplete label={t("form.effort")} description={effortNote} data={efforts} value={seat.effort} onChange={(effort) => { onChange({ effort }); }} dir="ltr" />
    </>
  );
};

/** What an agent's schedule does each time: the prompt it is given, or the plan it starts. */
const PromptOrPlan = ({ kind, prompt, onPrompt, plans, plan, onPlan }: Readonly<{ kind: Kind; prompt: string; onPrompt: (prompt: string) => void; plans: readonly string[] | null; plan: string | null; onPlan: (plan: string | null) => void }>) => {
  const { t } = useTranslation(NAMESPACES.schedules);
  if (kind === "prompt") {
    return <Textarea label={t("form.promptLabel")} placeholder={t("form.promptPlaceholder")} value={prompt} onChange={(event) => { onPrompt(event.currentTarget.value); }} autosize minRows={3} />;
  }
  return <PlanChoice plans={plans} plan={plan} onChange={onPlan} />;
};

/** A new schedule already set to start one project's plan. */
interface PlanPreset {
  readonly projectId: string;
  readonly plan: string;
}

/** Whether the schedule still lacks what it does: a prompt's words, or a plan on a project. A cleanup needs nothing more. */
const whatIsMissing = ({ cleaning, kind, prompt, onProject, plan }: Readonly<{ cleaning: boolean; kind: Kind; prompt: string; onProject: boolean; plan: string | null }>): boolean => {
  if (cleaning) return false;
  if (kind === "prompt") return prompt.trim() === "";
  return !onProject || plan === null;
};

const AddScheduleDrawer = ({ opened, onClose, preset = null }: Readonly<{ opened: boolean; onClose: () => void; preset?: PlanPreset | null }>) => {
  const { t } = useTranslation(NAMESPACES.schedules);
  const projects = useProjects();
  const ready = (projects.data?.projects ?? []).filter((project) => project.state === PROJECT_STATES.ready);
  const { call, error, busy } = useClick();
  const [more, setMore] = useState(false);
  const [name, setName] = useState("");
  const [where, setWhere] = useState<string>(preset?.projectId ?? PERSON);
  const [cadence, setCadence] = useState<Cadence>("daily");
  const [every, setEvery] = useState<number | string>(30);
  const [time, setTime] = useState("09:00");
  const [weekdays, setWeekdays] = useState<string[]>(["mon"]);
  const [monthday, setMonthday] = useState<number | string>(1);
  const [date, setDate] = useState("");
  const [kind, setKind] = useState<Kind>(preset === null ? "prompt" : "plan");
  const [cleanMode, setCleanMode] = useState<CleanMode>("preview");
  const [prompt, setPrompt] = useState("");
  const [plan, setPlan] = useState<string | null>(preset?.plan ?? null);
  const [extra, setExtra] = useState({ skill: "", context: "", host: "", model: "", effort: "", timezone: "" });
  const [overlap, setOverlap] = useState<string>("");
  const [missed, setMissed] = useState<string>("");
  const [limit, setLimit] = useState<number | string>("");
  const plans = usePlans(where);
  const onProject = where !== PERSON;
  // Cleaner runs on a project; a schedule of the person's cannot be a cleanup.
  const cleaning = kind === "clean" && onProject;
  const usesTime = cadence !== "minutes" && cadence !== "hours";
  const number = (value: number | string) => (typeof value === "number" ? value : undefined);

  /** What the schedule does each time; a cleanup starts no agent, so it names none. */
  const whatOf = (): Record<string, unknown> => {
    if (cleaning) return { clean: cleanMode };
    const agent = { skill: extra.skill, context: extra.context, host: extra.host, model: extra.model, effort: extra.effort };
    return { ...(kind === "plan" && onProject ? { plan: plan ?? "" } : { prompt }), ...agent };
  };

  const save = () => {
    const args: Record<string, unknown> = {
      name,
      cadence,
      projectId: where,
      ...(usesTime ? { time } : { every: number(every) }),
      ...(cadence === "weekly" ? { weekdays: weekdays.join(",") } : {}),
      ...(cadence === "monthly" ? { monthday: number(monthday) } : {}),
      ...(cadence === "once" ? { date } : {}),
      ...whatOf(),
      timezone: extra.timezone,
      overlap,
      missed,
      limit: number(limit),
    };
    call("schedule.add", Object.fromEntries(Object.entries(args).filter(([, value]) => value !== undefined)), onClose);
  };

  return (
    <Drawer opened={opened} onClose={onClose} position="right" size="lg" title={t("form.title")}>
      <Stack gap="md">
        <TextInput label={t("form.name")} value={name} onChange={(event) => { setName(event.currentTarget.value); }} required data-autofocus />
        <Select
          label={t("form.where")}
          data={[{ value: PERSON, label: t("person") }, ...ready.map((project) => ({ value: project.id, label: project.name }))]}
          value={where}
          onChange={(value) => {
            setWhere(value ?? PERSON);
            if ((value ?? PERSON) === PERSON && kind === "clean") setKind("prompt");
          }}
          allowDeselect={false}
        />
        <Select
          label={t("form.repeats")}
          data={CADENCES.map((value) => ({ value, label: t(`cadence.${value}`) }))}
          value={cadence}
          onChange={(value) => { if (value !== null) setCadence(value); }}
          allowDeselect={false}
        />
        {usesTime ? (
          <TextInput type="time" label={t("form.time")} value={time} onChange={(event) => { setTime(event.currentTarget.value); }} />
        ) : (
          <NumberInput label={t("form.every")} suffix={` ${cadence === "minutes" ? t("form.everyMinutes") : t("form.everyHours")}`} min={1} value={every} onChange={setEvery} />
        )}
        {cadence === "weekly" && (
          <Field label={t("form.weekdays")}>
            <Chip.Group multiple value={weekdays} onChange={setWeekdays}>
              <Group gap={4}>
                {WEEKDAYS.map((day) => (
                  <Chip key={day} value={day} size="xs">
                    {t(`weekdays.${day}`)}
                  </Chip>
                ))}
              </Group>
            </Chip.Group>
          </Field>
        )}
        {cadence === "monthly" && <NumberInput label={t("form.monthday")} min={1} max={31} value={monthday} onChange={setMonthday} />}
        {cadence === "once" && <TextInput type="date" label={t("form.date")} value={date} onChange={(event) => { setDate(event.currentTarget.value); }} />}
        <Field label={t("form.what")}>
          <SegmentedControl
            value={kind}
            onChange={(value) => { setKind(value === "plan" || value === "clean" ? value : "prompt"); }}
            data={[
              { value: "prompt", label: t("form.prompt") },
              { value: "plan", label: t("form.plan") },
              ...(onProject ? [{ value: "clean", label: t("form.clean") }] : []),
            ]}
          />
        </Field>
        {cleaning ? (
          <Field label={t("form.cleanMode")}>
            <SegmentedControl
              value={cleanMode}
              onChange={(value) => { setCleanMode(value === "apply" ? "apply" : "preview"); }}
              data={CLEAN_MODES.map((mode) => ({ value: mode, label: t(`cleanMode.${mode}`) }))}
            />
            <Text size="xs" c="dimmed">
              {t(`form.cleanHint.${cleanMode}`)}
            </Text>
          </Field>
        ) : (
          <PromptOrPlan kind={kind} prompt={prompt} onPrompt={setPrompt} plans={onProject ? (plans.data?.plans ?? []).map((candidate) => candidate.name) : null} plan={plan} onPlan={setPlan} />
        )}
        <Anchor component="button" type="button" size="sm" onClick={() => { setMore((value) => !value); }}>
          {more ? t("form.less") : t("form.more")}
        </Anchor>
        <Collapse expanded={more}>
          <Stack gap="sm">
            {!cleaning && (
              <>
                <TextInput label={t("form.skill")} value={extra.skill} onChange={(event) => { setExtra({ ...extra, skill: event.currentTarget.value }); }} dir="ltr" />
                <SeatFields plan={kind === "plan"} seat={extra} onChange={(change) => { setExtra({ ...extra, ...change }); }} />
              </>
            )}
            <TextInput label={t("form.timezone")} value={extra.timezone} onChange={(event) => { setExtra({ ...extra, timezone: event.currentTarget.value }); }} dir="ltr" />
            {!cleaning && <Textarea label={t("form.context")} value={extra.context} onChange={(event) => { setExtra({ ...extra, context: event.currentTarget.value }); }} autosize minRows={2} />}
            <Select label={t("form.overlap")} data={OVERLAPS.map((value) => ({ value, label: t(value === "skip" ? "form.overlapSkip" : "form.overlapQueue") }))} value={overlap || null} onChange={(value) => { setOverlap(value ?? ""); }} clearable />
            <Select label={t("form.missed")} data={MISSED.map((value) => ({ value, label: t(value === "run" ? "form.missedRun" : "form.missedSkip") }))} value={missed || null} onChange={(value) => { setMissed(value ?? ""); }} clearable />
            <NumberInput label={t("form.limit")} min={1} value={limit} onChange={setLimit} />
          </Stack>
        </Collapse>
        <Group justify="flex-end">
          <Button onClick={save} loading={busy} disabled={name.trim() === "" || whatIsMissing({ cleaning, kind, prompt, onProject, plan })}>
            {t("form.save")}
          </Button>
        </Group>
        {error !== null && <StateView state={{ kind: "failed", message: error }} />}
      </Stack>
    </Drawer>
  );
};

const tookSeconds = (run: ScheduleRunSummary) => (run.ended === null ? null : Math.max(0, Math.round((Date.parse(run.ended) - Date.parse(run.started)) / MS_PER_SECOND)));

const RunOutcome = ({ run }: Readonly<{ run: ScheduleRunSummary }>) => {
  const { t } = useTranslation(NAMESPACES.schedules);
  if (run.outcome === null) return <Badge variant="light">{t("runs.unfinished")}</Badge>;
  return (
    <Badge variant="light" color={OUTCOME_COLORS[run.outcome] ?? "gray"} data-testid="run-outcome">
      {t(`outcome.${run.outcome}`)}
    </Badge>
  );
};

/** Where a run went: its shift in the project, or the conversation it held. */
const RunLink = ({ run, projectId }: Readonly<{ run: ScheduleRunSummary; projectId: string | null }>) => {
  const { t } = useTranslation(NAMESPACES.schedules);
  if (run.shift !== null && projectId !== null) {
    return (
      <Anchor component={Link} to={projectRunPath(projectId, run.shift)} size="sm">
        {t("runs.shift", { id: run.shift })}
      </Anchor>
    );
  }
  return run.session === null ? "—" : t("runs.session", { id: run.session });
};

const runColumnsOf = (t: SchedulesT, format: Format, projectId: string | null): ColumnInput<ScheduleRunSummary>[] => [
  { key: "started", header: t("runs.started"), sortable: true, accessor: (run) => format.dateTime(run.started) },
  { key: "outcome", header: t("runs.outcome"), accessor: (run) => <RunOutcome run={run} /> },
  { key: "took", header: t("runs.took"), accessor: (run) => format.duration(tookSeconds(run)) },
  { key: "tokens", header: t("runs.tokens"), accessor: (run) => format.number(run.tokens) },
  { key: "link", header: t("runs.link"), accessor: (run) => <RunLink run={run} projectId={projectId} /> },
];

const RunsTable = ({ schedule }: Readonly<{ schedule: ScheduleSummary }>) => {
  const { t } = useTranslation(NAMESPACES.schedules);
  const format = useFormat();
  const runs = useScheduleRuns(schedule);
  const columns = useMemo(() => runColumnsOf(t, format, schedule.projectId), [t, format, schedule.projectId]);
  return (
    <QueryState isPending={runs.isPending} error={runs.error} hasData={runs.data !== undefined} onRetry={() => void runs.refetch()}>
      {(runs.data?.runs.length ?? 0) === 0 ? (
        <Text size="sm" c="dimmed">
          {t("runs.none")}
        </Text>
      ) : (
        <CatalogTable<ScheduleRunSummary>
          tableId={`schedule-runs-${scheduleKeyOf(schedule).replace("/", "-")}`}
          label={t("runs.title")}
          rows={[...(runs.data?.runs ?? [])].sort((left, right) => Date.parse(right.started) - Date.parse(left.started))}
          rowKey={(run) => run.id}
          columns={columns}
          toolsIn="list"
        />
      )}
    </QueryState>
  );
};

const ScheduleDrawer = ({ schedule, onClose }: Readonly<{ schedule: ScheduleSummary | null; onClose: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.schedules);
  const { call, error, busy } = useClick();
  const [removing, setRemoving] = useState(false);
  const [started, setStarted] = useState(false);
  if (schedule === null) return <Drawer opened={false} onClose={onClose} />;
  const key = scheduleKeyOf(schedule);
  return (
    <Drawer opened onClose={onClose} position="right" size="xl" title={schedule.name}>
      <Stack gap="md">
        <Group gap="xs">
          <Button
            size="xs"
            loading={busy}
            disabled={schedule.running}
            onClick={() => {
              setStarted(false);
              call("schedule.run", { schedule: key }, () => { setStarted(true); });
            }}
          >
            {t("actions.runNow")}
          </Button>
          <Button size="xs" variant="light" loading={busy} onClick={() => { call(schedule.active ? "schedule.pause" : "schedule.resume", { schedule: key }); }}>
            {schedule.active ? t("actions.pause") : t("actions.resume")}
          </Button>
          <Button size="xs" variant="light" color="red" onClick={() => { setRemoving(true); }}>
            {t("actions.remove")}
          </Button>
          {started && (
            <Text size="xs" c="teal" role="status">
              {t("actions.started")}
            </Text>
          )}
        </Group>
        {error !== null && <StateView state={{ kind: "failed", message: error }} />}
        <Title order={3} size="h5">
          {t("runs.title")}
        </Title>
        <RunsTable schedule={schedule} />
      </Stack>
      <Modal opened={removing} onClose={() => { setRemoving(false); }} title={t("actions.removeTitle", { name: schedule.name })} centered>
        <Stack gap="md">
          <Text size="sm">{t("actions.removeBody")}</Text>
          <Group justify="flex-end">
            <Button variant="default" onClick={() => { setRemoving(false); }}>
              {t("actions.cancel", { ns: NAMESPACES.common })}
            </Button>
            <Button
              color="red"
              onClick={() => {
                setRemoving(false);
                call("schedule.remove", { schedule: key }, onClose);
              }}
            >
              {t("actions.remove")}
            </Button>
          </Group>
        </Stack>
      </Modal>
    </Drawer>
  );
};

const SCHEDULE_STATE_COLORS = { running: "blue", active: "teal", paused: "gray" } as const;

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
  { key: "where", header: t("columns.where"), accessor: projectName },
  { key: "kind", header: t("columns.kind"), accessor: (schedule) => kindText(t, schedule) },
  { key: "cadence", header: t("columns.repeats"), accessor: (schedule) => t(`cadence.${schedule.cadence}`) },
  { key: "nextDue", header: t("columns.next"), sortable: true, accessor: (schedule) => nextDueText(t, format, schedule) },
  { key: "state", header: t("columns.state"), accessor: (schedule) => <ScheduleState schedule={schedule} /> },
];

/** Every schedule, the person's and each project's, with when it runs next and how its runs ended. */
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
  const [openKey, setOpenKey] = useState<string | null>(null);
  const list = schedules.data?.schedules ?? [];
  const keys = list.map(scheduleKeyOf);
  const readyIds = (projects.data?.projects ?? []).filter((project) => project.state === PROJECT_STATES.ready).map((project) => project.id);
  const projectList = projects.data?.projects;
  const projectName = useCallback(
    (schedule: ScheduleSummary) => (schedule.projectId === null ? t("person") : (projectList?.find((project) => project.id === schedule.projectId)?.name ?? schedule.projectPath ?? "")),
    [t, projectList],
  );
  const scheduleCard = useCallback((schedule: ScheduleSummary) => <ScheduleCard schedule={schedule} where={projectName(schedule)} />, [projectName]);
  const enumOf = (values: readonly string[]) => (values.length === 0 ? [""] : [...values]);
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
            every: { type: "number", minimum: 1, description: "For minutes or hours: how many between runs." },
            time: { type: "string", description: "The local time it runs, HH:MM." },
            weekdays: { type: "string", description: `For weekly: the days, comma-separated, from ${WEEKDAYS.join(", ")}.` },
            monthday: { type: "number", minimum: 1, maximum: 31, description: "For monthly: the day of the month." },
            date: { type: "string", description: "For once: the day, YYYY-MM-DD." },
            prompt: { type: "string", description: "What the agent does each time." },
            plan: { type: "string", description: "For a project schedule: the plan it starts as a shift." },
            clean: { type: "string", enum: ["", ...CLEAN_MODES], description: "For a project schedule: run Cleaner, recording what it finds (preview) or removing it (apply)." },
            skill: { type: "string", description: "A skill the run uses." },
            context: { type: "string", description: "Background the run starts with." },
            host: { type: "string", description: "The agent that runs it." },
            model: { type: "string", description: "The agent's model." },
            effort: { type: "string", description: "The model's effort." },
            overlap: { type: "string", enum: ["", ...OVERLAPS], description: "If it is still running when the next time comes." },
            missed: { type: "string", enum: ["", ...MISSED], description: "If a time passes while the app is closed." },
            limit: { type: "number", minimum: 1, description: "The longest one run may take, in minutes." },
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
      descriptor: { key: "schedule.open", kind: ACTION_KINDS.navigate, description: "Open a schedule: its last runs, and running it now, pausing or removing it.", arguments: scheduleArgument("The schedule.") },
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
      <PageAction label={t("add")} icon={<IconPlus size={16} />} onClick={() => { setAdding(true); }} />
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
      <Alert color="blue" variant="light">
        <Text size="sm">{t("onlyWhileOpen")}</Text>
      </Alert>
      {/* Mounted only while open, so each new schedule starts from an empty form. */}
      {adding && (
        <AddScheduleDrawer
          opened
          preset={preset}
          onClose={() => {
            setAdding(false);
            if (preset !== null) setParams({}, { replace: true });
          }}
        />
      )}
      <ScheduleDrawer schedule={opened} onClose={() => { setOpenKey(null); }} />
    </Stack>
  );
};
