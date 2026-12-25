import { ConfirmButton } from "@shared/ui/ConfirmButton";
import type { ScheduleSummary } from "@contracts/schedules";
import { NAMESPACES } from "@core/constants";
import { Anchor, Button, Group, SimpleGrid, Stack, Text, Title } from "@mantine/core";
import { useSeatName } from "@shared/agents/use-seat-name";
import { seatOfParts } from "@shared/agents/use-seat-offer";
import { Dialog } from "@shared/ui/Dialog";
import { useClick } from "@shared/catalog/use-click";
import { useFormat } from "@shared/format";
import { IconPencil } from "@tabler/icons-react";
import { StateView } from "@shared/ui/StateView";
import { type ReactNode, useState } from "react";
import { useTranslation } from "react-i18next";
import { scheduleKeyOf } from "./api";
import { isTimed } from "./problems";
import { RunsOf } from "./runs";
import { whenText } from "./when";
import { zoneName } from "./zones";
import { kindText, nextDueText, ScheduleState } from "./schedule-words";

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

/** One schedule, opened from the list. */
export const ScheduleDialog = ({ schedule, where, onClose, onEdit, onEveryRun }: Readonly<{ schedule: ScheduleSummary | null; where: string; onClose: () => void; onEdit: () => void; onEveryRun: () => void }>) => {
  if (schedule === null) return <Dialog opened={false} onClose={onClose} />;
  return (
    <Dialog opened onClose={onClose} size="xl" title={schedule.name}>
      {/* Keyed, so what was said about one schedule is never shown on another. */}
      <ScheduleDetails key={scheduleKeyOf(schedule)} schedule={schedule} where={where} onClose={onClose} onEdit={onEdit} onEveryRun={onEveryRun} />
    </Dialog>
  );
};
