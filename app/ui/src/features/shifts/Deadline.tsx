import type { ShiftDetail } from "@contracts/shifts";
import { NAMESPACES } from "@core/constants";
import { SECOND_MS } from "@core/time";
import { Button, Group, NumberInput, SegmentedControl, Stack, Text, TextInput } from "@mantine/core";
import { useClick } from "@shared/catalog/use-click";
import { useFormat } from "@shared/format";
import { useNow } from "@shared/hooks/use-now";
import { Dialog } from "@shared/ui/Dialog";
import { Section } from "@shared/ui/Section";
import { StateView } from "@shared/ui/StateView";
import { IconClockPlus } from "@tabler/icons-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { EXTEND_ACTION } from "./WaitingChanges";

const WAYS = ["hours", "until"] as const;
type Way = (typeof WAYS)[number];
const FIRST_HOURS = 2;

/** How much later the shift ends: hours added to its deadline, or the new time itself, on the person's own clock. */
const ExtendForm = ({ deadline, busy, error, onExtend }: Readonly<{ deadline: string; busy: boolean; error: string | null; onExtend: (request: { hours: number } | { until: string }) => void }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const format = useFormat();
  const [way, setWay] = useState<Way>("hours");
  const [hours, setHours] = useState<number | string>(FIRST_HOURS);
  const [until, setUntil] = useState("");
  const time = until === "" ? null : new Date(until);
  const late = time !== null && time.getTime() > Date.parse(deadline);
  const ready = way === "hours" ? typeof hours === "number" && hours >= 1 : late;
  return (
    <form
      onSubmit={(event) => {
        event.preventDefault();
        if (way === "hours" && typeof hours === "number") onExtend({ hours });
        else if (time !== null) onExtend({ until: time.toISOString() });
      }}
    >
      <Stack gap="md" data-testid="extend-shift">
        <Text size="sm">{t("deadline.now", { when: format.dateTime(deadline) })}</Text>
        <SegmentedControl value={way} onChange={(value) => { setWay(WAYS.find((each) => each === value) ?? "hours"); }} data={WAYS.map((value) => ({ value, label: t(`deadline.by.${value}`) }))} />
        {way === "hours" ? (
          <NumberInput label={t("deadline.hours")} value={hours} onChange={setHours} min={1} allowDecimal={false} allowNegative={false} data-autofocus />
        ) : (
          <TextInput type="datetime-local" label={t("deadline.time")} value={until} onChange={(event) => { setUntil(event.currentTarget.value); }} error={time !== null && !late ? t("deadline.later") : undefined} data-autofocus />
        )}
        {error !== null && <StateView state={{ kind: "failed", message: error }} />}
        <Group justify="flex-end">
          <Button type="submit" loading={busy} disabled={!ready}>{t("deadline.extend")}</Button>
        </Group>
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
        <ExtendForm deadline={deadline} busy={busy !== null} error={error} onExtend={(request) => { void click(EXTEND_ACTION, request).then((ran) => { if (ran) setExtending(false); }); }} />
      </Dialog>
    </Section>
  );
};
