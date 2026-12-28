import type { ShiftDetail } from "@contracts/shifts";
import { NAMESPACES } from "@core/constants";
import { HOUR_MS, SECOND_MS } from "@core/time";
import { Button, Group, NumberInput, SegmentedControl, Stack, Text, TextInput } from "@mantine/core";
import { useClick } from "@shared/catalog/use-click";
import { useFormat } from "@shared/format";
import { useNow } from "@shared/hooks/use-now";
import { Dialog } from "@shared/ui/Dialog";
import { DialogFooter } from "@shared/ui/DialogFooter";
import { Section } from "@shared/ui/Section";
import { StateView } from "@shared/ui/StateView";
import { IconClockPlus } from "@tabler/icons-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { EXTEND_ACTION } from "./WaitingChanges";

const WAYS = ["hours", "until"] as const;
type Way = (typeof WAYS)[number];
const FIRST_HOURS = 2;

/** The hours offered first; for a deadline that passed they cover the time since then too, so the shift ends in the future. */
const firstHours = (deadline: string, now: number): number => FIRST_HOURS + Math.floor(Math.max(0, now - Date.parse(deadline)) / HOUR_MS);

const isWholeHours = (hours: number | string): hours is number => typeof hours === "number" && Number.isInteger(hours) && hours >= 1;

/** The moment the hours added to the deadline, or the time picked, come to; null while they name none. */
const endOf = (way: Way, hours: number | string, until: string, deadline: string): Date | null => {
  if (way === "hours" && !isWholeHours(hours)) return null;
  const end = new Date(way === "hours" ? Date.parse(deadline) + Number(hours) * HOUR_MS : until);
  return Number.isNaN(end.getTime()) ? null : end;
};

/** How much later the shift ends: hours added to its deadline, or the new time itself, on the person's own clock. The field says when that is, or what to change. */
const ExtendForm = ({ deadline, now, busy, error, onExtend }: Readonly<{ deadline: string; now: number; busy: boolean; error: string | null; onExtend: (request: { hours: number } | { until: string }) => void }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const format = useFormat();
  const [way, setWay] = useState<Way>("hours");
  const [hours, setHours] = useState<number | string>(() => firstHours(deadline, now));
  const [until, setUntil] = useState("");
  const end = endOf(way, hours, until, deadline);
  const when = end === null ? "" : format.dateTime(end.toISOString());
  const findProblem = (): string | undefined => {
    if (end === null) return way === "hours" ? t("deadline.wholeHours") : undefined;
    if (end.getTime() <= Date.parse(deadline)) return t("deadline.later");
    return end.getTime() <= now ? t("deadline.gone", { when }) : undefined;
  };
  const problem = findProblem();
  const isReady = end !== null && problem === undefined;
  const ends = isReady ? t("deadline.ends", { when }) : undefined;
  return (
    <form
      onSubmit={(event) => {
        event.preventDefault();
        if (way === "hours" && isWholeHours(hours)) onExtend({ hours });
        else if (end !== null) onExtend({ until: end.toISOString() });
      }}
    >
      <Stack gap="md" data-testid="extend-shift">
        <Text size="sm">{now < Date.parse(deadline) ? t("deadline.now", { when: format.dateTime(deadline) }) : t("deadline.passed")}</Text>
        <SegmentedControl aria-label={t("deadline.extendTitle")} value={way} onChange={(value) => { setWay(WAYS.find((each) => each === value) ?? "hours"); }} data={WAYS.map((value) => ({ value, label: t(`deadline.by.${value}`) }))} />
        {way === "hours" ? (
          <NumberInput label={t("deadline.hours")} description={ends} error={problem} inputWrapperOrder={["label", "input", "description", "error"]} value={hours} onChange={setHours} min={1} allowDecimal={false} allowNegative={false} data-autofocus />
        ) : (
          <TextInput type="datetime-local" label={t("deadline.time")} description={end === null ? t("deadline.later") : ends} error={problem} inputWrapperOrder={["label", "input", "description", "error"]} value={until} onChange={(event) => { setUntil(event.currentTarget.value); }} data-autofocus />
        )}
        <DialogFooter note={error !== null && <StateView state={{ kind: "failed", message: error }} />}>
          <Button type="submit" loading={busy} disabled={!isReady}>{t("deadline.extend")}</Button>
        </DialogFooter>
      </Stack>
    </form>
  );
};

/** When the running shift stops and how long is left, with a way to end it later. Nothing for a shift with no deadline. */
export const Deadline = ({ shift }: Readonly<{ shift: ShiftDetail }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const format = useFormat();
  const { deadline } = shift;
  const now = useNow(deadline !== undefined);
  const { click, busy, error } = useClick();
  const [extending, setExtending] = useState(false);
  if (deadline === undefined) return null;
  const left = Math.round((Date.parse(deadline) - now) / SECOND_MS);
  return (
    <Section title={t("deadline.title")}>
      <Group justify="space-between" data-testid="shift-deadline">
        <Stack gap={0}>
          <Text size="sm" fw={600}>{format.dateTime(deadline)}</Text>
          <Text size="sm" c="dimmed">{left > 0 ? t("deadline.left", { length: format.duration(left) }) : t("deadline.passed")}</Text>
        </Stack>
        <Button size="xs" variant="default" leftSection={<IconClockPlus size={14} />} onClick={() => { setExtending(true); }}>
          {t("deadline.extend")}
        </Button>
      </Group>
      <Dialog opened={extending} onClose={() => { setExtending(false); }} title={t("deadline.extendTitle")}>
        <ExtendForm deadline={deadline} now={now} busy={busy !== null} error={error} onExtend={(request) => { void click(EXTEND_ACTION, request).then((ran) => { if (ran) setExtending(false); }); }} />
      </Dialog>
    </Section>
  );
};
