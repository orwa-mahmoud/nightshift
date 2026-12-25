import { CADENCES, SCHEDULE_ACCESS, type ScheduleSummary } from "@contracts/schedules";
import { NAMESPACES } from "@core/constants";
import { Anchor, Collapse, NumberInput, SegmentedControl, Select, Stack, Text, Textarea, TextInput } from "@mantine/core";
import type { SeatOffer } from "@shared/agents/use-seat-offer";
import { projectChoices, useProjectNames } from "@shared/project-names";
import { readyProjects, useProjects } from "@shared/projects/use-projects";
import { CLEAN_MODES, MISSED, OVERLAPS } from "@shared/schedules/choices";
import { withSaved } from "@shared/ui/choices";
import { useTranslation } from "react-i18next";
import { type ChangeValues, choosesAccess, doesOf, isOnProject, type ScheduleValues } from "./form-values";
import { isTimed, NAME_MAX, type ScheduleProblems, WHOLE_MAX } from "./problems";
import { PERSON } from "./schedule-arguments";
import { Field, PlanField, SeatFields } from "./schedule-fields";
import { SkillField } from "./SkillField";
import { ZoneField } from "./ZoneField";

interface PartProps {
  readonly values: ScheduleValues;
  readonly problems: ScheduleProblems;
  /** The form is on its way, so its texts take no more words. */
  readonly saving: boolean;
  readonly onChange: ChangeValues;
}

/** What to do about a field that is wrong, in words. */
const useProblemWords = () => {
  const { t } = useTranslation(NAMESPACES.schedules);
  return (problem: "name" | "nameLong" | "prompt" | "heading" | "limit" | undefined): string | undefined => (problem === undefined ? undefined : t(`form.problems.${problem}`, { max: NAME_MAX }));
};

/** A folder's own name: the last part of its path. */
const folderName = (path: string): string => path.split(/[\\/]/).findLast((part) => part !== "") ?? path;

/** The schedule's name, where it belongs, which a saved one keeps, and how often it repeats. */
export const NameFields = ({ schedule, values, problems, saving, onChange }: PartProps & Readonly<{ schedule: ScheduleSummary | null }>) => {
  const { t } = useTranslation(NAMESPACES.schedules);
  const { t: tCommon } = useTranslation();
  const said = useProblemWords();
  const projects = useProjects();
  const projectNames = useProjectNames();
  const savedProject = () => projectNames.get(values.where) ?? (schedule?.projectPath == null ? values.where : folderName(schedule.projectPath));
  const whereNote = (): string | undefined => {
    if (schedule !== null) return t("form.whereStays");
    if (projects.isPending) return tCommon("states.loading");
    return projects.isError ? t("form.projectsUnread") : undefined;
  };
  return (
    <>
      <TextInput label={t("form.name")} value={values.name} onChange={(event) => { onChange({ name: event.currentTarget.value }); }} readOnly={saving} error={said(problems.name)} required dir="auto" data-autofocus />
      <Select
        label={t("form.where")}
        data={withSaved([{ value: PERSON, label: t("person") }, ...projectChoices(readyProjects(projects.data), projectNames)], [values.where], savedProject)}
        value={values.where}
        // A plan is one project's own, and Cleaner runs on a project.
        onChange={(value) => { onChange({ where: value ?? PERSON, plan: null, kind: doesOf({ kind: values.kind, where: value ?? PERSON }) }); }}
        allowDeselect={false}
        disabled={schedule !== null}
        description={whereNote()}
      />
      <Select
        label={t("form.repeats")}
        data={CADENCES.map((value) => ({ value, label: t(`cadence.${value}`) }))}
        value={values.cadence}
        onChange={(value) => { if (value !== null) onChange({ cadence: value }); }}
        allowDeselect={false}
      />
    </>
  );
};

/** What the schedule does each time: a prompt, a plan, or Cleaner on a project. */
export const WhatFields = ({ values, problems, saving, onChange }: PartProps) => {
  const { t } = useTranslation(NAMESPACES.schedules);
  const said = useProblemWords();
  const { cadence, cleanMode } = values;
  const onProject = isOnProject(values);
  const does = doesOf(values);
  return (
    <>
      <Field label={t("form.what")}>
        <SegmentedControl
          value={values.kind}
          onChange={(value) => { onChange({ kind: value === "plan" || value === "clean" ? value : "prompt" }); }}
          data={[
            { value: "prompt", label: t("form.prompt") },
            { value: "plan", label: t("form.plan") },
            ...(onProject ? [{ value: "clean", label: t("form.clean") }] : []),
          ]}
        />
      </Field>
      {does === "clean" && (
        <Field label={t("form.cleanMode")}>
          <SegmentedControl
            value={cleanMode}
            onChange={(value) => { onChange({ cleanMode: value === "apply" ? "apply" : "preview" }); }}
            data={CLEAN_MODES.map((mode) => ({ value: mode, label: t(`cleanMode.${mode}`) }))}
          />
          <Text size="xs" c="dimmed">
            {t(`form.cleanHint.${cleanMode}`)}
          </Text>
        </Field>
      )}
      {does === "plan" && <PlanField projectId={onProject ? values.where : null} plan={values.plan} repeats={cadence !== "once"} problem={problems.plan} onChange={(plan) => { onChange({ plan }); }} />}
      {does === "prompt" && (
        <Textarea
          label={t("form.promptLabel")}
          placeholder={t(cadence === "once" ? "form.promptPlaceholderOnce" : "form.promptPlaceholder")}
          value={values.prompt}
          onChange={(event) => { onChange({ prompt: event.currentTarget.value }); }}
          readOnly={saving}
          error={said(problems.prompt)}
          withAsterisk
          dir="auto"
          autosize
          minRows={3}
        />
      )}
    </>
  );
};

/** What the agent of a prompt may reach. */
const AccessField = ({ access, onChange }: Readonly<Pick<ScheduleValues, "access"> & { onChange: ChangeValues }>) => {
  const { t } = useTranslation(NAMESPACES.schedules);
  return (
    <Field label={t("form.access")}>
      <SegmentedControl
        value={access}
        onChange={(value) => { onChange({ access: value === SCHEDULE_ACCESS.full ? SCHEDULE_ACCESS.full : SCHEDULE_ACCESS.project }); }}
        data={Object.values(SCHEDULE_ACCESS).map((value) => ({ value, label: t(`access.${value}`) }))}
      />
      <Text size="xs" c="dimmed">
        {t(`form.accessHint.${access}`)}
      </Text>
    </Field>
  );
};

/** What a schedule can do without: its agent, and how its runs behave. It opens on the person's press, or `opened`. */
export const MoreFields = ({ values, problems, saving, onChange, offer, opened, onToggle }: PartProps & Readonly<{ offer: SeatOffer; opened: boolean; onToggle: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.schedules);
  const said = useProblemWords();
  const does = doesOf(values);
  const prompting = does === "prompt";
  return (
    <>
      <Anchor component="button" type="button" size="sm" aria-expanded={opened} onClick={onToggle}>
        {opened ? t("form.less") : t("form.more")}
      </Anchor>
      <Collapse expanded={opened}>
        <Stack gap="sm">
          {does !== "clean" && <SeatFields plan={does === "plan"} offer={offer} onChange={(seat) => { onChange({ seat }); }} />}
          {choosesAccess(values) && <AccessField access={values.access} onChange={onChange} />}
          {prompting && (
            <>
              <SkillField skill={values.skill} onChange={(skill) => { onChange({ skill }); }} />
              <Textarea label={t("form.context")} description={t("form.contextHint")} value={values.context} onChange={(event) => { onChange({ context: event.currentTarget.value }); }} readOnly={saving} error={said(problems.context)} dir="auto" autosize minRows={2} />
            </>
          )}
          {isTimed(values.cadence) && <ZoneField zone={values.timezone} onChange={(timezone) => { onChange({ timezone }); }} />}
          {prompting && <Select label={t("form.overlap")} data={OVERLAPS.map((value) => ({ value, label: t(value === "skip" ? "form.overlapSkip" : "form.overlapQueue") }))} value={values.overlap} onChange={(value) => { if (value !== null) onChange({ overlap: value }); }} allowDeselect={false} />}
          <Select label={t("form.missed")} data={MISSED.map((value) => ({ value, label: t(value === "run" ? "form.missedRun" : "form.missedSkip") }))} value={values.missed} onChange={(value) => { if (value !== null) onChange({ missed: value }); }} allowDeselect={false} />
          {prompting && <NumberInput label={t("form.limit")} description={t("form.limitHint")} min={1} max={WHOLE_MAX} allowDecimal={false} value={values.limit} onChange={(limit) => { onChange({ limit }); }} error={said(problems.limit)} />}
        </Stack>
      </Collapse>
    </>
  );
};
