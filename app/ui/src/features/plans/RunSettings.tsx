import type { Plan, PlanRun, RunChecks, RunChoice, RunQuestions } from "@contracts/plans";
import { ASK_TIMEOUTS, CHECK_TIMES } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { Group, NumberInput, Select, Stack, Text } from "@mantine/core";
import { useActionClick } from "@shared/catalog/use-action-click";
import { useRunLines } from "@shared/records/run-lines";
import { StateView } from "@shared/ui/StateView";
import { type ReactNode, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { PLAN_ACTIONS } from "./PlanActions";

const TIMES = Object.values(CHECK_TIMES);
/** What a choice starts at when it needs a number: three items, half an hour. */
const COUNTS = { [CHECK_TIMES.items]: 3, [CHECK_TIMES.minutes]: 30 } as const;
const WAIT_MINUTES = 10;
/** The select's value for a question that is never asked. */
const GO_ON = "go-on";
const NO_LIMIT = 0;

/** A whole number that is saved when the person leaves the field or presses Enter. */
const Count = ({ label, value, unit, onSave }: Readonly<{ label: string; value: number; unit: string; onSave: (value: number) => void }>) => {
  const [typed, setTyped] = useState<number | string>(value);
  useEffect(() => { setTyped(value); }, [value]);
  const save = () => {
    const next = Number(typed);
    if (!Number.isInteger(next) || next < 1) setTyped(value);
    else if (next !== value) onSave(next);
  };
  return (
    <NumberInput
      aria-label={label}
      size="xs"
      w={120}
      min={1}
      allowDecimal={false}
      allowNegative={false}
      value={typed}
      suffix={` ${unit}`}
      onChange={setTyped}
      onBlur={save}
      onKeyDown={(event) => { if (event.key === "Enter") { event.preventDefault(); save(); } }}
    />
  );
};

const Row = ({ label, choice, says, children }: Readonly<{ label: string; choice: RunChoice<unknown>; says: string; children: ReactNode }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  return (
    <Stack gap={4} data-testid="run-setting" data-source={choice.source}>
      <Text size="sm" fw={500}>
        {label}
      </Text>
      <Group gap="xs">{children}</Group>
      <Text size="xs" c="dimmed">
        {says} {t(`run.source.${choice.source}`)}
      </Text>
    </Stack>
  );
};

/**
 * How the plan's run will work: when its checks run, what happens to a question only the person can
 * answer, and how long it may last. Each shows today's value, where it comes from and what it does,
 * and is written on the plan as it is chosen. It reaches that run alone.
 */
export const RunSettings = ({ projectId, planKey, run }: Readonly<{ projectId: string; planKey: Plan["key"]; run: PlanRun }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const lines = useRunLines();
  const saving = useActionClick(PLAN_ACTIONS.run);
  const set = (change: Readonly<{ checks?: RunChecks; questions?: RunQuestions; hours?: number }>) => { saving.send({ projectId, planKey, ...change }); };
  const checks = run.checks.value;
  const questions = run.questions.value;
  const hours = run.hours.value;
  const pickChecks = (value: string | null) => {
    const kind = TIMES.find((time) => time === value);
    if (kind === undefined) return;
    set({ checks: { kind, count: kind === CHECK_TIMES.items || kind === CHECK_TIMES.minutes ? COUNTS[kind] : null } });
  };
  const pickQuestions = (value: string | null) => {
    const then = ASK_TIMEOUTS.find((rule) => rule === value);
    set({ questions: then === undefined ? { ask: false, minutes: null, then: "default" } : { ask: true, minutes: questions.minutes ?? WAIT_MINUTES, then } });
  };
  return (
    <Stack gap="md" data-testid="run-settings">
      <Row label={t("run.checks.label")} choice={run.checks} says={lines.checks(checks)}>
        <Select aria-label={t("run.checks.label")} size="xs" w={240} data={TIMES.map((time) => ({ value: time, label: t(`run.checks.${time}`) }))} value={checks?.kind ?? null} placeholder={t("run.checks.plan")} onChange={pickChecks} allowDeselect={false} disabled={saving.pending} comboboxProps={{ withinPortal: false }} />
        {checks?.count != null && <Count label={t("run.checks.count")} value={checks.count} unit={t(checks.kind === CHECK_TIMES.items ? "run.units.items" : "run.units.minutes")} onSave={(count) => { set({ checks: { kind: checks.kind, count } }); }} />}
      </Row>
      <Row label={t("run.questions.label")} choice={run.questions} says={lines.questions(questions)}>
        <Select aria-label={t("run.questions.label")} size="xs" w={240} data={[{ value: GO_ON, label: t("run.questions.go-on") }, ...ASK_TIMEOUTS.map((rule) => ({ value: rule, label: t(`run.questions.${rule}`) }))]} value={questions.ask ? questions.then : GO_ON} onChange={pickQuestions} allowDeselect={false} disabled={saving.pending} comboboxProps={{ withinPortal: false }} />
        {questions.ask && <Count label={t("run.questions.waitMinutes")} value={questions.minutes ?? WAIT_MINUTES} unit={t("run.units.minutes")} onSave={(minutes) => { set({ questions: { ...questions, minutes } }); }} />}
      </Row>
      <Row label={t("run.hours.label")} choice={run.hours} says={lines.hours(hours)}>
        <Select
          aria-label={t("run.hours.label")}
          size="xs"
          w={240}
          data={[{ value: "none", label: t("run.hours.none") }, { value: "some", label: t("run.hours.some") }]}
          value={hours === NO_LIMIT ? "none" : "some"}
          onChange={(value) => { set({ hours: value === "some" ? Math.max(hours, 1) : NO_LIMIT }); }}
          allowDeselect={false}
          disabled={saving.pending}
          comboboxProps={{ withinPortal: false }}
        />
        {hours !== NO_LIMIT && <Count label={t("run.hours.count")} value={hours} unit={t("run.units.hours")} onSave={(next) => { set({ hours: next }); }} />}
      </Row>
      {saving.problem !== null && <StateView state={{ kind: "failed", message: saving.problem }} />}
    </Stack>
  );
};
