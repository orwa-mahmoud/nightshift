import { type Cadence, CADENCES, SCHEDULE_ACCESS, type ScheduleAccess, type ScheduleSummary } from "@contracts/schedules";
import { seatOf } from "@contracts/agents";
import { NAMESPACES } from "@core/constants";
import { dayKey } from "@core/format";
import { Anchor, Button, Collapse, Group, NumberInput, SegmentedControl, Select, Stack, Text, Textarea, TextInput } from "@mantine/core";
import { Dialog } from "@shared/ui/Dialog";
import { AGENT_FLAGS, type SeatParts, useSeatOffer } from "@shared/agents/use-seat-offer";
import { MODEL_ROLES } from "@contracts/settings";
import { useClick } from "@shared/catalog/use-click";
import { projectChoices, useProjectNames } from "@shared/project-names";
import { readyProjects, useProjects } from "@shared/projects/use-projects";
import { CLEAN_MODES, MISSED, OVERLAPS } from "@shared/schedules/choices";
import { withSaved } from "@shared/ui/choices";
import { ConfirmDialog } from "@shared/ui/ConfirmButton";
import { useHeldWords } from "@shared/ui/held-words";
import { StateView } from "@shared/ui/StateView";
import { scheduleKeyOf } from "./api";
import { isTimed, NAME_MAX, problemsOf, type ScheduleDraft, type ScheduleProblems, WHOLE_MAX } from "./problems";
import { SkillField } from "./SkillField";
import { ZoneField } from "./ZoneField";
import { clockIn } from "./zones";
import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { Field, PlanField, SeatFields, WhenFields } from "./schedule-fields";
import { changedArguments, PERSON } from "./schedule-arguments";

type CleanMode = (typeof CLEAN_MODES)[number];

type Kind = ScheduleSummary["kind"];

/** The first field with something wrong in it: a control marked so, or the first control of a group marked so. */
const FIRST_WRONG = '[aria-invalid="true"], [data-problem] input';

/** The agent whose sandbox a schedule's access opens; the others keep the access they are set to themselves. */
const SANDBOXED_HOST = "codex";

/** A new schedule already set to start one project's plan. */
interface PlanPreset {
  readonly projectId: string;
  readonly plan: string;
}

/** The time of day a new schedule starts at until the person says another. */
const FIRST_TIME = "09:00";

/** The next day on which the clock reaches `time`: today while it is still to come, else tomorrow. */
const nextDayAt = (time: string): string => {
  const now = new Date();
  const isPast = time <= `${String(now.getHours()).padStart(2, "0")}:${String(now.getMinutes()).padStart(2, "0")}`;
  return dayKey(new Date(now.getFullYear(), now.getMonth(), now.getDate() + (isPast ? 1 : 0)));
};

/** A folder's own name: the last part of its path. */
const folderName = (path: string): string => path.split(/[\\/]/).findLast((part) => part !== "") ?? path;

/** What a new schedule starts as, or one that starts a plan: how often it runs, and what. */
const startOf = (schedule: ScheduleSummary | null, preset: PlanPreset | null): { readonly cadence: Cadence; readonly kind: Kind; readonly weekdays: readonly string[] } => {
  const { cadence, kind }: { cadence: Cadence; kind: Kind } = schedule ?? (preset === null ? { cadence: "daily", kind: "prompt" } : { cadence: "once", kind: "plan" });
  const days = schedule?.fields.weekdays ?? [];
  return { cadence, kind, weekdays: days.length === 0 ? ["mon"] : days };
};

/**
 * The form a schedule is made with. With `schedule` it opens filled in with that one, and changes it.
 * One that starts a plan takes the plan's name and runs once, as a plan is worked.
 */
export const ScheduleDialogForm = ({ opened, onClose, preset = null, schedule = null }: Readonly<{ opened: boolean; onClose: () => void; preset?: PlanPreset | null; schedule?: ScheduleSummary | null }>) => {
  const set = schedule?.fields;
  const start = startOf(schedule, preset);
  const { t } = useTranslation(NAMESPACES.schedules);
  const { t: tCommon } = useTranslation();
  const projects = useProjects();
  const projectNames = useProjectNames();
  const { call, error, busy } = useClick();
  const [more, setMore] = useState(false);
  const [name, setName] = useState(schedule?.name ?? preset?.plan ?? "");
  const [where, setWhere] = useState<string>(schedule?.projectId ?? preset?.projectId ?? PERSON);
  const [cadence, setCadence] = useState<Cadence>(start.cadence);
  const [every, setEvery] = useState<number | string>(set?.every ?? 30);
  const [time, setTime] = useState(set?.time ?? FIRST_TIME);
  const [weekdays, setWeekdays] = useState<string[]>([...start.weekdays]);
  const [monthday, setMonthday] = useState<number | string>(set?.monthday ?? 1);
  const [date, setDate] = useState(set?.date ?? nextDayAt(FIRST_TIME));
  const [kind, setKind] = useState<Kind>(start.kind);
  const [cleanMode, setCleanMode] = useState<CleanMode>(schedule?.clean ?? "preview");
  const [prompt, setPrompt] = useState(set?.prompt ?? "");
  const [plan, setPlan] = useState<string | null>(set?.plan ?? preset?.plan ?? null);
  const [skill, setSkill] = useState(set?.skill ?? "");
  const [context, setContext] = useState(set?.context ?? "");
  const [seat, setSeat] = useState<SeatParts>({ host: schedule?.host ?? "", model: schedule?.model ?? "", effort: schedule?.effort ?? "" });
  const [timezone, setTimezone] = useState(set?.timezone ?? "");
  const [access, setAccess] = useState<ScheduleAccess>(schedule?.access ?? SCHEDULE_ACCESS.project);
  const [overlap, setOverlap] = useState<string>(set?.overlap ?? OVERLAPS[0]);
  const [missed, setMissed] = useState<string>(set?.missed ?? MISSED[0]);
  const [limit, setLimit] = useState<number | string>(set?.limit ?? "");
  /** How many times the person asked to save: what is wrong shows from the first. */
  const [asked, setAsked] = useState(0);
  const [leaving, setLeaving] = useState(false);
  const form = useRef<HTMLFormElement>(null);
  useEffect(() => {
    if (asked > 0) form.current?.querySelector<HTMLElement>(FIRST_WRONG)?.focus();
  }, [asked]);

  const onProject = where !== PERSON;
  // Cleaner runs on a project; a schedule of the person's cannot be a cleanup.
  const cleaning = kind === "clean" && onProject;
  const startsPlan = kind === "plan";
  const prompting = !cleaning && !startsPlan;
  const offer = useSeatOffer(seat, { use: startsPlan ? "shift" : "chat", role: startsPlan ? MODEL_ROLES.coordinator : MODEL_ROLES.chat, projectId: onProject ? where : null });
  const hasAccess = prompting && (seat.host === "" || seatOf(seat.host)?.host === SANDBOXED_HOST);
  const number = (value: number | string) => (typeof value === "number" ? value : undefined);
  const kindOf = (): ScheduleDraft["kind"] => {
    if (cleaning) return "clean";
    return startsPlan ? "plan" : "prompt";
  };
  /** Whether the one time a schedule runs is as it was saved: it may have passed, and stays. */
  const isSameTime = set?.date === date && set.time === time && (set.timezone ?? "") === timezone;
  const wrongNow = (): ScheduleProblems => problemsOf({ name, cadence, every, time, weekdays, monthday, date, kind: kindOf(), onProject, prompt, context, plan, limit }, isSameTime ? null : clockIn(timezone));
  const problems: ScheduleProblems = asked === 0 ? {} : wrongNow();

  /** What the schedule does each time, with only the fields that kind of schedule takes. */
  const whatOf = (): Record<string, unknown> => {
    if (cleaning) return { clean: cleanMode };
    if (startsPlan) return { plan: plan ?? "", ...seat };
    return { prompt, ...(hasAccess ? { access } : {}), skill, context, ...seat, overlap, limit: number(limit) ?? (schedule === null ? undefined : "") };
  };

  /** Everything the form says of the schedule. */
  const argumentsNow = (): Record<string, unknown> => ({
    name,
    cadence,
    projectId: where,
    ...(isTimed(cadence) ? { time, timezone } : { every: number(every) }),
    ...(cadence === "weekly" ? { weekdays: weekdays.join(",") } : {}),
    ...(cadence === "monthly" ? { monthday: number(monthday) } : {}),
    ...(cadence === "once" ? { date } : {}),
    ...whatOf(),
    missed,
  });
  const [opening] = useState(argumentsNow);

  const save = () => {
    if (busy !== null) return;
    setAsked((count) => count + 1);
    const wrong = wrongNow();
    const cannot = !cleaning && offer.agentFlag === AGENT_FLAGS.cannot;
    // What is wrong among the further options shows them.
    if (cannot || wrong.context !== undefined || wrong.limit !== undefined) setMore(true);
    if (cannot || Object.keys(wrong).length > 0) return;
    const args = argumentsNow();
    if (schedule === null) {
      call("schedule.add", Object.fromEntries(Object.entries(args).filter(([, value]) => value !== undefined)), onClose);
      return;
    }
    const changed = changedArguments(opening, args);
    if (Object.keys(changed).length === 0) onClose();
    else call("schedule.change", { ...changed, schedule: scheduleKeyOf(schedule) }, onClose);
  };

  /** Whether something was written for the agent, which is dropped only on the person's word. */
  const isWritten = prompt !== (set?.prompt ?? "") || context !== (set?.context ?? "");
  useHeldWords(opened && isWritten);
  const close = () => {
    if (isWritten) setLeaving(true);
    else onClose();
  };
  /** What to do about a field that is wrong, in words. */
  const said = (problem: "name" | "nameLong" | "prompt" | "heading" | "limit" | undefined): string | undefined => (problem === undefined ? undefined : t(`form.problems.${problem}`, { max: NAME_MAX }));
  const savedProject = () => projectNames.get(where) ?? (schedule?.projectPath == null ? where : folderName(schedule.projectPath));
  const whereNote = (): string | undefined => {
    if (schedule !== null) return t("form.whereStays");
    if (projects.isPending) return tCommon("states.loading");
    return projects.isError ? t("form.projectsUnread") : undefined;
  };

  return (
    <>
      <Dialog opened={opened} onClose={close} size="lg" title={schedule === null ? t("form.title") : t("form.changeTitle", { name: schedule.name })}>
        <form ref={form} noValidate onSubmit={(event) => { event.preventDefault(); save(); }}>
          <Stack gap="md">
            <TextInput label={t("form.name")} value={name} onChange={(event) => { setName(event.currentTarget.value); }} error={said(problems.name)} required dir="auto" data-autofocus />
            <Select
              label={t("form.where")}
              data={withSaved([{ value: PERSON, label: t("person") }, ...projectChoices(readyProjects(projects.data), projectNames)], [where], savedProject)}
              value={where}
              onChange={(value) => {
                setWhere(value ?? PERSON);
                // A plan is one project's own.
                setPlan(null);
                if ((value ?? PERSON) === PERSON && kind === "clean") setKind("prompt");
              }}
              allowDeselect={false}
              disabled={schedule !== null}
              description={whereNote()}
            />
            <Select
              label={t("form.repeats")}
              data={CADENCES.map((value) => ({ value, label: t(`cadence.${value}`) }))}
              value={cadence}
              onChange={(value) => { if (value !== null) setCadence(value); }}
              allowDeselect={false}
            />
            <WhenFields cadence={cadence} when={{ every, time, weekdays, monthday, date }} problems={problems} onChange={{ every: setEvery, time: setTime, weekdays: setWeekdays, monthday: setMonthday, date: setDate }} />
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
            {cleaning && (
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
            )}
            {startsPlan && <PlanField projectId={onProject ? where : null} plan={plan} repeats={cadence !== "once"} problem={problems.plan} onChange={setPlan} />}
            {prompting && (
              <Textarea
                label={t("form.promptLabel")}
                placeholder={t(cadence === "once" ? "form.promptPlaceholderOnce" : "form.promptPlaceholder")}
                value={prompt}
                onChange={(event) => { setPrompt(event.currentTarget.value); }}
                error={said(problems.prompt)}
                withAsterisk
                dir="auto"
                autosize
                minRows={3}
              />
            )}
            <Anchor component="button" type="button" size="sm" aria-expanded={more} onClick={() => { setMore((value) => !value); }}>
              {more ? t("form.less") : t("form.more")}
            </Anchor>
            <Collapse expanded={more}>
              <Stack gap="sm">
                {!cleaning && <SeatFields plan={startsPlan} offer={offer} onChange={setSeat} />}
                {hasAccess && (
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
                {prompting && (
                  <>
                    <SkillField skill={skill} onChange={setSkill} />
                    <Textarea label={t("form.context")} description={t("form.contextHint")} value={context} onChange={(event) => { setContext(event.currentTarget.value); }} error={said(problems.context)} dir="auto" autosize minRows={2} />
                  </>
                )}
                {isTimed(cadence) && <ZoneField zone={timezone} onChange={setTimezone} />}
                {prompting && <Select label={t("form.overlap")} data={OVERLAPS.map((value) => ({ value, label: t(value === "skip" ? "form.overlapSkip" : "form.overlapQueue") }))} value={overlap} onChange={(value) => { if (value !== null) setOverlap(value); }} allowDeselect={false} />}
                <Select label={t("form.missed")} data={MISSED.map((value) => ({ value, label: t(value === "run" ? "form.missedRun" : "form.missedSkip") }))} value={missed} onChange={(value) => { if (value !== null) setMissed(value); }} allowDeselect={false} />
                {prompting && <NumberInput label={t("form.limit")} description={t("form.limitHint")} min={1} max={WHOLE_MAX} allowDecimal={false} value={limit} onChange={setLimit} error={said(problems.limit)} />}
              </Stack>
            </Collapse>
            {error !== null && <StateView state={{ kind: "failed", message: error }} />}
            <Group justify="flex-end">
              <Button type="submit" loading={busy !== null}>
                {t(schedule === null ? "form.save" : "form.saveChanges")}
              </Button>
            </Group>
          </Stack>
        </form>
      </Dialog>
      <ConfirmDialog opened={leaving} title={t("form.leave.title")} body={t("form.leave.body")} action={t("form.leave.action")} onClose={() => { setLeaving(false); }} onConfirm={onClose} />
    </>
  );
};
