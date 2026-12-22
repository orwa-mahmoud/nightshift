import { CADENCES, SCHEDULE_ACCESS, SCHEDULE_SCOPES, WEEKDAYS, type Cadence, type ScheduleAccess, type ScheduleChange, type ScheduleFields, type ScheduleSummary, type ScheduleTarget } from "@contracts/schedules";
import type { AgentInfo, EffortSupport } from "@contracts/agents";
import { EFFORT_SUPPORT, seatOf, seatText } from "@contracts/agents";
import { NAMESPACES } from "@core/constants";
import { dayKey } from "@core/format";
import { Anchor, Autocomplete, Button, Chip, Collapse, Group, NumberInput, SegmentedControl, Select, Stack, Text, Textarea, TextInput } from "@mantine/core";
import { Dialog } from "@shared/ui/Dialog";
import { connectionOf, isSetUp, useAgents } from "@shared/agents/use-agents";
import { useModelPreferences } from "@shared/settings/use-settings";
import { ModelFlag } from "@shared/agents/ModelFlag";
import { pickable } from "@shared/agents/model-choices";
import { MODEL_ROLES, modelConnectionKey } from "@contracts/settings";
import { useClick } from "@shared/catalog/use-click";
import { usePlans } from "@shared/plans/use-plans";
import { readyProjects, useProjects } from "@shared/projects/use-projects";
import { StateView } from "@shared/ui/StateView";
import { scheduleKeyOf } from "./api";
import { type ReactNode, useState } from "react";
import { useTranslation } from "react-i18next";

export const OVERLAPS = ["skip", "queue"] as const;
/** What a cleanup schedule does each time: preview records what Cleaner finds, apply removes it. */
export const CLEAN_MODES = ["preview", "apply"] as const;
type CleanMode = (typeof CLEAN_MODES)[number];
type Kind = ScheduleSummary["kind"];
export const MISSED = ["run", "skip"] as const;
/** The project choice that stands for the person: a schedule of their own, run in no project. */
export const PERSON = "";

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
  for (const name of ["overlap", "missed", "clean", "access"] as const) if (typeof args[name] === "string" && args[name] !== "") fields[name] = args[name];
  return fields;
};

/** The fields a `schedule.change` call sets: one left out stays, and an empty text takes its value off. */
export const changesOf = (args: Readonly<Record<string, unknown>>): ScheduleChange => {
  const changes: Record<string, string | number | readonly string[]> = {};
  for (const name of [...TEXT_FIELDS, "overlap", "missed", "clean", "access", "cadence"] as const) {
    const value = args[name];
    if (typeof value === "string") changes[name] = value.trim();
  }
  for (const name of NUMBER_FIELDS) {
    const value = args[name];
    if (value === "" || (typeof value === "number" && Number.isFinite(value))) changes[name] = value;
  }
  if (typeof args.weekdays === "string") changes.weekdays = args.weekdays.split(",").map((day) => day.trim()).filter((day) => day !== "");
  return changes;
};

/** A `schedule.add` call's arguments as the server's target and fields. */
export const requestOf = (args: Readonly<Record<string, unknown>>): { target: ScheduleTarget; fields: ScheduleFields } => {
  const projectId = typeof args.projectId === "string" ? args.projectId : PERSON;
  return { target: projectId === PERSON ? { scope: SCHEDULE_SCOPES.person } : { scope: SCHEDULE_SCOPES.project, projectId }, fields: fieldsOf(args) };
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
const effortSupportOf = (agent: AgentInfo, plan: boolean): EffortSupport => (plan ? agent.capabilities.shiftEffort : agent.capabilities.chatEffort);

/**
 * The agent a schedule runs on, with its model and effort. Each takes what the agents list and
 * anything typed: an agent as `host` or `host/connection`, a model the agent did not list, a level
 * of its own. Left empty, a plan runs on its own Coordinator and a prompt on the schedule default. What the agent cannot apply to
 * this kind of schedule is said under the field, before the schedule is saved.
 */
const SeatFields = ({ plan, seat, onChange }: Readonly<{ plan: boolean; seat: { host: string; model: string; effort: string }; onChange: (change: Partial<{ host: string; model: string; effort: string }>) => void }>) => {
  const { t } = useTranslation(NAMESPACES.schedules);
  const { agents, overview } = useAgents();
  const fits = agents.filter((agent) => (plan ? agent.capabilities.shift : agent.capabilities.chat));
  const named = seatOf(seat.host);
  const agent = agents.find((candidate) => candidate.host === named?.host);
  const connection = agent === undefined ? undefined : connectionOf(agent, named?.connection);
  const preferences = useModelPreferences();
  // A scheduled plan picks for the coordinator, a scheduled prompt for a conversation: each in the person's order.
  const models = agent === undefined || connection === undefined ? [] : pickable(connection.models, preferences, modelConnectionKey(agent.host, connection.id), { role: plan ? MODEL_ROLES.coordinator : MODEL_ROLES.chat }, [seat.model]);
  const efforts = [...new Set((models.find((model) => model.id === seat.model)?.efforts ?? models.flatMap((model) => model.efforts)))];
  const noteKey = agent === undefined ? undefined : EFFORT_NOTES[effortSupportOf(agent, plan)];
  const cannot = agent !== undefined && !(plan ? agent.capabilities.shift : agent.capabilities.chat);
  const effortNote = noteKey === undefined ? undefined : t(noteKey, { agent: agent?.title ?? "" });
  const scheduleDefault = overview.data?.scheduleDefault == null ? t("form.hostDefaultInstalled") : t("form.hostDefault", { seat: overview.data.scheduleDefault });
  const leftEmpty = plan ? t("form.hostOfPlan") : scheduleDefault;
  const noSeatKey = plan ? "form.hostNoWorker" : "form.hostNoChat";
  return (
    <>
      <Autocomplete
        label={t("form.host")}
        description={leftEmpty}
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
const PromptOrPlan = ({ kind, once, prompt, onPrompt, plans, plan, onPlan }: Readonly<{ kind: Kind; once: boolean; prompt: string; onPrompt: (prompt: string) => void; plans: readonly string[] | null; plan: string | null; onPlan: (plan: string | null) => void }>) => {
  const { t } = useTranslation(NAMESPACES.schedules);
  if (kind === "prompt") {
    return <Textarea label={t("form.promptLabel")} placeholder={t(once ? "form.promptPlaceholderOnce" : "form.promptPlaceholder")} value={prompt} onChange={(event) => { onPrompt(event.currentTarget.value); }} autosize minRows={3} />;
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

/** Whether a schedule of this kind starts at a time of day, and not every so many minutes or hours. */
const isTimed = (cadence: Cadence): boolean => cadence !== "minutes" && cadence !== "hours";

/** When a schedule starts, as its form holds it. */
interface When {
  readonly every: number | string;
  readonly time: string;
  readonly weekdays: string[];
  readonly monthday: number | string;
  readonly date: string;
}

/** The fields that say when, for how often it repeats. */
const WhenFields = ({ cadence, when, onChange }: Readonly<{ cadence: Cadence; when: When; onChange: { readonly [Key in keyof When]: (value: When[Key]) => void } }>) => {
  const { t } = useTranslation(NAMESPACES.schedules);
  return (
    <>
      {isTimed(cadence) ? (
        <TextInput type="time" label={t("form.time")} value={when.time} onChange={(event) => { onChange.time(event.currentTarget.value); }} />
      ) : (
        <NumberInput label={t("form.every")} suffix={` ${cadence === "minutes" ? t("form.everyMinutes") : t("form.everyHours")}`} min={1} value={when.every} onChange={onChange.every} />
      )}
      {cadence === "weekly" && (
        <Field label={t("form.weekdays")}>
          <Chip.Group multiple value={when.weekdays} onChange={onChange.weekdays}>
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
      {cadence === "monthly" && <NumberInput label={t("form.monthday")} min={1} max={31} value={when.monthday} onChange={onChange.monthday} />}
      {cadence === "once" && <TextInput type="date" label={t("form.date")} value={when.date} onChange={(event) => { onChange.date(event.currentTarget.value); }} />}
    </>
  );
};

/** The time of day a new schedule starts at until the person says another. */
const FIRST_TIME = "09:00";

/** The next day on which the clock reaches `time`: today while it is still to come, else tomorrow. */
const nextDayAt = (time: string): string => {
  const now = new Date();
  const isPast = time <= `${String(now.getHours()).padStart(2, "0")}:${String(now.getMinutes()).padStart(2, "0")}`;
  return dayKey(new Date(now.getFullYear(), now.getMonth(), now.getDate() + (isPast ? 1 : 0)));
};

/**
 * The form a schedule is made with. With `schedule` it opens filled in with that one, and changes it.
 * One that starts a plan takes the plan's name and runs once, as a plan is worked.
 */
export const ScheduleDialogForm = ({ opened, onClose, preset = null, schedule = null }: Readonly<{ opened: boolean; onClose: () => void; preset?: PlanPreset | null; schedule?: ScheduleSummary | null }>) => {
  const set = schedule?.fields;
  const { t } = useTranslation(NAMESPACES.schedules);
  const projects = useProjects();
  const ready = readyProjects(projects.data);
  const { call, error, busy } = useClick();
  const [more, setMore] = useState(false);
  const [name, setName] = useState(schedule?.name ?? preset?.plan ?? "");
  const [where, setWhere] = useState<string>(schedule?.projectId ?? preset?.projectId ?? PERSON);
  const [cadence, setCadence] = useState<Cadence>(schedule?.cadence ?? (preset === null ? "daily" : "once"));
  const [every, setEvery] = useState<number | string>(set?.every ?? 30);
  const [time, setTime] = useState(set?.time ?? FIRST_TIME);
  const [weekdays, setWeekdays] = useState<string[]>(set === undefined || set.weekdays.length === 0 ? ["mon"] : [...set.weekdays]);
  const [monthday, setMonthday] = useState<number | string>(set?.monthday ?? 1);
  const [date, setDate] = useState(set?.date ?? nextDayAt(FIRST_TIME));
  const [kind, setKind] = useState<Kind>(schedule?.kind ?? (preset === null ? "prompt" : "plan"));
  const [cleanMode, setCleanMode] = useState<CleanMode>(schedule?.clean ?? "preview");
  const [prompt, setPrompt] = useState(set?.prompt ?? "");
  const [plan, setPlan] = useState<string | null>(set?.plan ?? preset?.plan ?? null);
  const [extra, setExtra] = useState({ skill: set?.skill ?? "", context: set?.context ?? "", host: schedule?.host ?? "", model: schedule?.model ?? "", effort: schedule?.effort ?? "", timezone: set?.timezone ?? "" });
  const [access, setAccess] = useState<ScheduleAccess>(schedule?.access ?? SCHEDULE_ACCESS.project);
  const [overlap, setOverlap] = useState<string>(set?.overlap ?? "");
  const [missed, setMissed] = useState<string>(set?.missed ?? "");
  const [limit, setLimit] = useState<number | string>(set?.limit ?? "");
  const plans = usePlans(where === PERSON ? null : where);
  const onProject = where !== PERSON;
  /** The waiting plans, and the one already chosen, which may have been started since. */
  const planNames = [...new Set([...(plans.data?.plans ?? []).map((candidate) => candidate.name), ...(plan === null ? [] : [plan])])];
  // Cleaner runs on a project; a schedule of the person's cannot be a cleanup.
  const cleaning = kind === "clean" && onProject;
  const number = (value: number | string) => (typeof value === "number" ? value : undefined);

  /** What the schedule does each time; a cleanup starts no agent, so it names none. */
  const whatOf = (): Record<string, unknown> => {
    if (cleaning) return { clean: cleanMode };
    const agent = { skill: extra.skill, context: extra.context, host: extra.host, model: extra.model, effort: extra.effort };
    return kind === "plan" && onProject ? { plan: plan ?? "", ...agent } : { prompt, access, ...agent };
  };

  const save = () => {
    const args: Record<string, unknown> = {
      name,
      cadence,
      projectId: where,
      ...(isTimed(cadence) ? { time } : { every: number(every) }),
      ...(cadence === "weekly" ? { weekdays: weekdays.join(",") } : {}),
      ...(cadence === "monthly" ? { monthday: number(monthday) } : {}),
      ...(cadence === "once" ? { date } : {}),
      ...whatOf(),
      timezone: extra.timezone,
      overlap,
      missed,
      limit: number(limit),
    };
    if (schedule === null) {
      call("schedule.add", Object.fromEntries(Object.entries(args).filter(([, value]) => value !== undefined)), onClose);
      return;
    }
    // It stays where it belongs; every other field says what it is now, empty or not.
    const changed = Object.fromEntries(Object.entries(args).filter(([key, value]) => key !== "projectId" && value !== undefined));
    call("schedule.change", { ...changed, limit: number(limit) ?? "", schedule: scheduleKeyOf(schedule) }, onClose);
  };

  return (
    <Dialog opened={opened} onClose={onClose} size="lg" title={schedule === null ? t("form.title") : t("form.changeTitle", { name: schedule.name })}>
      <Stack gap="md">
        <TextInput label={t("form.name")} value={name} onChange={(event) => { setName(event.currentTarget.value); }} required dir="auto" data-autofocus />
        <Select
          label={t("form.where")}
          data={[{ value: PERSON, label: t("person") }, ...ready.map((project) => ({ value: project.id, label: project.name }))]}
          value={where}
          onChange={(value) => {
            setWhere(value ?? PERSON);
            if ((value ?? PERSON) === PERSON && kind === "clean") setKind("prompt");
          }}
          allowDeselect={false}
          disabled={schedule !== null}
          {...(schedule === null ? {} : { description: t("form.whereStays") })}
        />
        <Select
          label={t("form.repeats")}
          data={CADENCES.map((value) => ({ value, label: t(`cadence.${value}`) }))}
          value={cadence}
          onChange={(value) => { if (value !== null) setCadence(value); }}
          allowDeselect={false}
        />
        <WhenFields cadence={cadence} when={{ every, time, weekdays, monthday, date }} onChange={{ every: setEvery, time: setTime, weekdays: setWeekdays, monthday: setMonthday, date: setDate }} />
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
          <PromptOrPlan kind={kind} once={cadence === "once"} prompt={prompt} onPrompt={setPrompt} plans={onProject ? planNames : null} plan={plan} onPlan={setPlan} />
        )}
        <Anchor component="button" type="button" size="sm" onClick={() => { setMore((value) => !value); }}>
          {more ? t("form.less") : t("form.more")}
        </Anchor>
        <Collapse expanded={more}>
          <Stack gap="sm">
            {!cleaning && !(kind === "plan" && onProject) && (
              <Field label={t("form.access")}>
                <SegmentedControl
                  value={access}
                  onChange={(value) => { setAccess(value === SCHEDULE_ACCESS.full ? SCHEDULE_ACCESS.full : SCHEDULE_ACCESS.project); }}
                  data={Object.values(SCHEDULE_ACCESS).map((value) => ({ value, label: t(`access.${value}`) }))}
                />
                <Text size="xs" c="dimmed">
                  {t(`form.accessHint.${access}`)}
                </Text>
              </Field>
            )}
            {!cleaning && (
              <>
                <TextInput label={t("form.skill")} value={extra.skill} onChange={(event) => { setExtra({ ...extra, skill: event.currentTarget.value }); }} dir="ltr" />
                <SeatFields plan={kind === "plan"} seat={extra} onChange={(change) => { setExtra({ ...extra, ...change }); }} />
              </>
            )}
            <TextInput label={t("form.timezone")} value={extra.timezone} onChange={(event) => { setExtra({ ...extra, timezone: event.currentTarget.value }); }} dir="ltr" />
            {!cleaning && <Textarea label={t("form.context")} value={extra.context} onChange={(event) => { setExtra({ ...extra, context: event.currentTarget.value }); }} autosize minRows={2} />}
            <Select label={t("form.overlap")} data={OVERLAPS.map((value) => ({ value, label: t(value === "skip" ? "form.overlapSkip" : "form.overlapQueue") }))} value={overlap || null} onChange={(value) => { setOverlap(value ?? ""); }} clearable={schedule === null} />
            <Select label={t("form.missed")} data={MISSED.map((value) => ({ value, label: t(value === "run" ? "form.missedRun" : "form.missedSkip") }))} value={missed || null} onChange={(value) => { setMissed(value ?? ""); }} clearable={schedule === null} />
            <NumberInput label={t("form.limit")} min={1} value={limit} onChange={setLimit} />
          </Stack>
        </Collapse>
        {error !== null && <StateView state={{ kind: "failed", message: error }} />}
        <Group justify="flex-end">
          <Button onClick={save} loading={busy !== null} disabled={name.trim() === "" || whatIsMissing({ cleaning, kind, prompt, onProject, plan })}>
            {t(schedule === null ? "form.save" : "form.saveChanges")}
          </Button>
        </Group>
      </Stack>
    </Dialog>
  );
};
