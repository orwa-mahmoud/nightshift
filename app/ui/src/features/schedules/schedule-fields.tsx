import { type Cadence, WEEKDAYS } from "@contracts/schedules";
import { seatOf } from "@contracts/agents";
import { NAMESPACES } from "@core/constants";
import { Anchor, Chip, Group, NumberInput, Select, Stack, Text, TextInput } from "@mantine/core";
import { AgentSelect, EffortSelect, ModelSelect } from "@shared/agents/SeatFields";
import { useAgentsOverview } from "@shared/agents/use-agents";
import type { SeatOffer, SeatParts } from "@shared/agents/use-seat-offer";
import { useSeatName } from "@shared/agents/use-seat-name";
import { usePlans } from "@shared/plans/use-plans";
import { projectTabPath } from "@shared/project-tabs";
import { withSaved } from "@shared/ui/choices";
import { StateView } from "@shared/ui/StateView";
import { isTimed, MONTH_DAY_MAX, type ScheduleProblems, WHOLE_MAX } from "./problems";
import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";

export const Field = ({ label, error, children }: Readonly<{ label: string; error?: string | undefined; children: ReactNode }>) => (
  <Stack gap={4} role="group" aria-label={label} data-problem={error === undefined ? undefined : true}>
    <Text size="sm" fw={500}>
      {label}
    </Text>
    {children}
    {error !== undefined && (
      <Text size="xs" c="red">
        {error}
      </Text>
    )}
  </Stack>
);

/** The waiting plan a schedule starts; only a project has plans to choose from. */
export const PlanField = ({ projectId, plan, repeats, problem, onChange }: Readonly<{ projectId: string | null; plan: string | null; repeats: boolean; problem: ScheduleProblems["plan"]; onChange: (plan: string | null) => void }>) => {
  const { t } = useTranslation(NAMESPACES.schedules);
  const { t: tCommon } = useTranslation();
  const plans = usePlans(projectId);
  if (projectId === null) {
    return (
      <Text size="sm" c={problem === undefined ? "dimmed" : "red"} role={problem === undefined ? undefined : "alert"}>
        {t("form.planOnlyProject")}
      </Text>
    );
  }
  if (plans.isError && plans.data === undefined) return <StateView state={{ kind: "failed", message: t("form.plansUnread"), onRetry: () => { void plans.refetch(); } }} />;
  const names = [...new Set((plans.data?.plans ?? []).map(({ name }) => name))];
  const isStarted = plan !== null && plans.data !== undefined && !names.includes(plan);
  const description = (): ReactNode => {
    if (plans.isPending) return tCommon("states.loading");
    if (names.length > 0) return repeats ? t("form.planOnce") : undefined;
    return (
      <>
        {t("form.plansNone")}{" "}
        <Anchor inherit component={Link} to={projectTabPath(projectId, "plans")}>
          {t("form.openPlans")}
        </Anchor>
      </>
    );
  };
  return (
    <Stack gap={4}>
      <Select
        label={t("form.planLabel")}
        description={description()}
        error={problem === undefined ? undefined : t(`form.problems.${problem}`)}
        data={withSaved(names.map((name) => ({ value: name, label: name })), [plan])}
        value={plan}
        onChange={onChange}
        disabled={names.length === 0 && plan === null}
        nothingFoundMessage={tCommon("states.noMatch")}
        searchable
        withAsterisk
      />
      {isStarted && (
        <Text size="xs" c="orange" role="status">
          {t("form.planGone", { plan })}
        </Text>
      )}
    </Stack>
  );
};

/**
 * The agent a schedule runs on, with its model and effort, each picked from what the agents list.
 * Left empty, a plan runs on its own Coordinator and a prompt on the schedule default. What the
 * agent cannot do for this kind of schedule is said under the field, before the schedule is saved.
 */
export const SeatFields = ({ plan, offer, onChange }: Readonly<{ plan: boolean; offer: SeatOffer; onChange: (seat: SeatParts) => void }>) => {
  const { t } = useTranslation(NAMESPACES.schedules);
  const overview = useAgentsOverview();
  const seatName = useSeatName();
  const chosen = seatOf(overview.data?.scheduleDefault ?? "");
  const scheduleDefault = chosen === null ? t("form.hostDefaultInstalled") : t("form.hostDefault", { seat: seatName(chosen) });
  return (
    <>
      <AgentSelect label={t("form.host")} offer={offer} onChange={onChange} empty={plan ? t("form.hostOfPlan") : scheduleDefault} cannot={t(plan ? "form.hostNoWorker" : "form.hostNoChat", { agent: offer.title })} />
      <ModelSelect label={t("form.model")} offer={offer} onChange={onChange} />
      <EffortSelect label={t("form.effort")} offer={offer} onChange={onChange} />
    </>
  );
};

/** When a schedule starts, as its form holds it. */
interface When {
  readonly every: number | string;
  readonly time: string;
  readonly weekdays: string[];
  readonly monthday: number | string;
  readonly date: string;
}

/** The last day every month has: a schedule on a later one runs on a shorter month's last day. */
const EVERY_MONTH_DAY = 28;

/** The fields that say when, for how often it repeats. */
export const WhenFields = ({ cadence, when, problems, onChange }: Readonly<{ cadence: Cadence; when: When; problems: ScheduleProblems; onChange: { readonly [Key in keyof When]: (value: When[Key]) => void } }>) => {
  const { t } = useTranslation(NAMESPACES.schedules);
  const said = (problem: "every" | "time" | "weekdays" | "monthday" | "date" | "datePast" | undefined) => (problem === undefined ? undefined : t(`form.problems.${problem}`, { max: MONTH_DAY_MAX }));
  return (
    <>
      {isTimed(cadence) ? (
        <TextInput type="time" label={t("form.time")} value={when.time} onChange={(event) => { onChange.time(event.currentTarget.value); }} error={said(problems.time)} />
      ) : (
        <NumberInput label={t("form.every")} suffix={` ${cadence === "minutes" ? t("form.everyMinutes") : t("form.everyHours")}`} min={1} max={WHOLE_MAX} allowDecimal={false} value={when.every} onChange={onChange.every} error={said(problems.every)} />
      )}
      {cadence === "weekly" && (
        <Field label={t("form.weekdays")} error={said(problems.weekdays)}>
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
      {cadence === "monthly" && (
        <NumberInput label={t("form.monthday")} description={Number(when.monthday) > EVERY_MONTH_DAY ? t("form.monthdayShort") : undefined} min={1} max={MONTH_DAY_MAX} allowDecimal={false} value={when.monthday} onChange={onChange.monthday} error={said(problems.monthday)} />
      )}
      {cadence === "once" && <TextInput type="date" label={t("form.date")} value={when.date} onChange={(event) => { onChange.date(event.currentTarget.value); }} error={said(problems.date)} />}
    </>
  );
};
