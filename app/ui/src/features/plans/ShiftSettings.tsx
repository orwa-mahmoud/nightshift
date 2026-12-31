import type { Plan, PlanShift, ShiftChecks, ShiftQuestions } from "@contracts/plans";
import { ASK_TIMEOUTS, CHECK_TIMES } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { Select, Stack, Switch } from "@mantine/core";
import { useActionClick } from "@shared/catalog/use-action-click";
import { useShiftLines } from "@shared/records/shift-lines";
import { StateView } from "@shared/ui/StateView";
import { useTranslation } from "react-i18next";
import { PLAN_ACTIONS } from "./action-keys";
import { Count, SettingRow } from "@shared/settings/SettingRow";

const TIMES = Object.values(CHECK_TIMES);
/** What a choice starts at when it needs a number: three items, half an hour. */
const COUNTS = { [CHECK_TIMES.items]: 3, [CHECK_TIMES.minutes]: 30 } as const;
const WAIT_MINUTES = 10;
/** The select's value for a question that is never asked. */
const GO_ON = "go-on";
const NO_LIMIT = 0;
/** The rule that waits as long as it takes, so it has no minutes to set. */
const [, , NO_END] = ASK_TIMEOUTS;

/**
 * How the plan's shift will work: when its checks run, what happens to a question only the person can
 * answer, how long it may last, whether its work is committed and pushed, and which bugs it fixes. Each shows today's value, where it comes from and what it does,
 * and is written on the plan as it is chosen. It reaches that shift alone.
 */
export const ShiftSettings = ({ projectId, planKey, shift }: Readonly<{ projectId: string; planKey: Plan["key"]; shift: PlanShift }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const lines = useShiftLines();
  const saving = useActionClick(PLAN_ACTIONS.shift);
  const set = (change: Readonly<{ checks?: ShiftChecks; questions?: ShiftQuestions; hours?: number; commit?: boolean; push?: boolean; bugs?: boolean }>) => { saving.send({ projectId, planKey, ...change }); };
  const checks = shift.checks.value;
  const questions = shift.questions.value;
  const hours = shift.hours.value;
  const pickChecks = (value: string | null) => {
    const kind = TIMES.find((time) => time === value);
    if (kind === undefined) return;
    set({ checks: { kind, count: kind === CHECK_TIMES.items || kind === CHECK_TIMES.minutes ? COUNTS[kind] : null } });
  };
  const pickQuestions = (value: string | null) => {
    const onTimeout = ASK_TIMEOUTS.find((rule) => rule === value);
    set({ questions: onTimeout === undefined ? { ask: false, minutes: null, onTimeout: "default" } : { ask: true, minutes: questions.minutes ?? WAIT_MINUTES, onTimeout } });
  };
  return (
    <Stack gap="md" data-testid="shift-settings">
      <SettingRow label={t("shift.checks.label")} choice={shift.checks} says={lines.checks(checks)}>
        <Select aria-label={t("shift.checks.label")} size="xs" w={240} data={TIMES.map((time) => ({ value: time, label: t(`shift.checks.${time}`) }))} value={checks?.kind ?? null} placeholder={t("shift.checks.plan")} onChange={pickChecks} allowDeselect={false} disabled={saving.pending} />
        {checks?.count != null && <Count label={t("shift.checks.count")} value={checks.count} unit={t(checks.kind === CHECK_TIMES.items ? "shift.units.items" : "shift.units.minutes")} saving={saving.pending} onSave={(count) => { set({ checks: { kind: checks.kind, count } }); }} />}
      </SettingRow>
      <SettingRow label={t("shift.questions.label")} choice={shift.questions} says={lines.questions(questions)}>
        <Select aria-label={t("shift.questions.label")} size="xs" w={240} data={[{ value: GO_ON, label: t("shift.questions.go-on") }, ...ASK_TIMEOUTS.map((rule) => ({ value: rule, label: t(`shift.questions.${rule}`) }))]} value={questions.ask ? questions.onTimeout : GO_ON} onChange={pickQuestions} allowDeselect={false} disabled={saving.pending} />
        {questions.ask && questions.onTimeout !== NO_END && <Count label={t("shift.questions.waitMinutes")} value={questions.minutes ?? WAIT_MINUTES} unit={t("shift.units.minutes")} saving={saving.pending} onSave={(minutes) => { set({ questions: { ...questions, minutes } }); }} />}
      </SettingRow>
      <SettingRow label={t("shift.hours.label")} choice={shift.hours} says={lines.hours(hours)}>
        <Select
          aria-label={t("shift.hours.label")}
          size="xs"
          w={240}
          data={[{ value: "none", label: t("shift.hours.none") }, { value: "some", label: t("shift.hours.some") }]}
          value={hours === NO_LIMIT ? "none" : "some"}
          onChange={(value) => { set({ hours: value === "some" ? Math.max(hours, 1) : NO_LIMIT }); }}
          allowDeselect={false}
          disabled={saving.pending}
        />
        {hours !== NO_LIMIT && <Count label={t("shift.hours.count")} value={hours} unit={t("shift.units.hours")} saving={saving.pending} onSave={(next) => { set({ hours: next }); }} />}
      </SettingRow>
      <SettingRow label={t("shift.commit.label")} choice={shift.commit} says={t(shift.commit.value ? "shift.commit.says.on" : "shift.commit.says.off")}>
        <Switch aria-label={t("shift.commit.label")} checked={shift.commit.value} disabled={saving.pending} onChange={(event) => { set({ commit: event.currentTarget.checked }); }} />
      </SettingRow>
      <SettingRow label={t("shift.push.label")} choice={shift.push} says={t(shift.push.value ? "shift.push.says.on" : "shift.push.says.off")}>
        <Switch aria-label={t("shift.push.label")} checked={shift.push.value} disabled={saving.pending} onChange={(event) => { set({ push: event.currentTarget.checked }); }} />
      </SettingRow>
      <SettingRow label={t("shift.bugs.label")} choice={shift.bugs} says={t(shift.bugs.value ? "shift.bugs.says.on" : "shift.bugs.says.off")}>
        <Switch aria-label={t("shift.bugs.label")} checked={shift.bugs.value} disabled={saving.pending} onChange={(event) => { set({ bugs: event.currentTarget.checked }); }} />
      </SettingRow>
      {saving.problem !== null && <StateView state={{ kind: "failed", message: saving.problem }} />}
    </Stack>
  );
};
