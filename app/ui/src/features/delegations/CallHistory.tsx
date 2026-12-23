import type { Receipt } from "@contracts/catalog";
import { RECEIPT_REASONS, RECEIPT_STATUSES } from "@contracts/catalog";
import { NAMESPACES } from "@core/constants";
import { Badge, Button, Group, Paper, Stack, Text } from "@mantine/core";
import { CALL_STATES, type CallRecord } from "@shared/catalog/catalog";
import { useCallHistory, useCatalog } from "@shared/catalog/context";
import { useActionClick } from "@shared/catalog/use-action-click";
import { OnBehalfLines } from "@shared/delegation/OnBehalf";
import { useChangeWords } from "@shared/delegation/change-words";
import { REPRESENTATIVE_KEYS } from "@shared/delegation/guidance";
import { useFormat } from "@shared/format";
import { ConfirmButton } from "@shared/ui/ConfirmButton";
import { StateView } from "@shared/ui/StateView";
import surfaces from "@shared/ui/surfaces.module.css";
import { useTranslation } from "react-i18next";

type Outcome = "queued" | "running" | "waiting" | "done" | "declined" | "refused" | "stale" | "failed";

const outcomeOf = (record: CallRecord): Outcome => {
  if (record.state === CALL_STATES.queued && record.receipt === null) return "queued";
  if (record.state === CALL_STATES.running) return "running";
  const receipt = record.receipt;
  if (receipt === null) return "queued";
  if (receipt.status === RECEIPT_STATUSES.awaitingApproval) return "waiting";
  if (receipt.status === RECEIPT_STATUSES.executed) return "done";
  if (receipt.status === RECEIPT_STATUSES.stale) return "stale";
  if (receipt.status === RECEIPT_STATUSES.failed) return "failed";
  return receipt.reason === RECEIPT_REASONS.declinedByPerson ? "declined" : "refused";
};

const COLORS: Readonly<Record<Outcome, string>> = { queued: "gray", running: "blue", waiting: "yellow", done: "green", declined: "gray", refused: "red", stale: "orange", failed: "red" };

/** The shift a delegated start began, from its receipt, so the person can stop it. */
const startedShift = (record: CallRecord): { projectId: string; shiftId: string } | null => {
  const receipt: Receipt | null = record.receipt;
  if (record.key !== REPRESENTATIVE_KEYS.startShift || receipt?.status !== RECEIPT_STATUSES.executed) return null;
  const result = receipt.result;
  const projectId = record.args.projectId;
  if (typeof result !== "object" || result === null || !("shiftId" in result) || typeof result.shiftId !== "string" || typeof projectId !== "string") return null;
  return { projectId, shiftId: result.shiftId };
};

const Entry = ({ record }: Readonly<{ record: CallRecord }>) => {
  const { t } = useTranslation(NAMESPACES.delegation);
  const format = useFormat();
  const catalog = useCatalog();
  const says = useChangeWords();
  const outcome = outcomeOf(record);
  const open = outcome === "queued" || outcome === "running" || outcome === "waiting";
  const shift = startedShift(record);
  const stop = useActionClick(REPRESENTATIVE_KEYS.stopShift);
  return (
    <Paper p="sm" radius="md" className={surfaces.solid} data-testid="call-record" data-key={record.key} data-outcome={outcome}>
      <Stack gap={6}>
        <Group justify="space-between" wrap="nowrap">
          <Group gap="xs" wrap="nowrap" style={{ minInlineSize: 0 }}>
            <Text size="sm" fw={500}>{says(record.key, t(`history.other.${record.kind}`))}</Text>
            <Badge variant="light" color={COLORS[outcome]}>
              {t(`history.outcomes.${outcome}`)}
            </Badge>
          </Group>
          <Text size="xs" c="dimmed">
            {format.dateTime(record.at)}
          </Text>
        </Group>
        <OnBehalfLines onBehalf={record.onBehalf} allowedBy={record.receipt?.allowedBy} />
        <Group gap="xs">
          {open && (
            <Button size="compact-xs" variant="light" color="red" onClick={() => { catalog.takeOver(record.idempotencyKey); }}>
              {t("history.takeOver")}
            </Button>
          )}
          {shift !== null && (
            <ConfirmButton size="compact-xs" variant="subtle" loading={stop.pending} label={t("history.stopShift")} body={t("history.stopBody")} onConfirm={() => { stop.send({ ...shift, reason: "" }); }} />
          )}
        </Group>
        {stop.problem !== null && <StateView state={{ kind: "failed", message: stop.problem }} />}
      </Stack>
    </Paper>
  );
};

/** What agents asked the app to do and the person-only changes, newest first, with who stood behind each. */
export const CallHistory = () => {
  const { t } = useTranslation(NAMESPACES.delegation);
  const history = useCallHistory();
  if (history.length === 0) return <Text size="sm" c="dimmed">{t("history.empty")}</Text>;
  return (
    <Stack gap="sm" data-testid="call-history">
      <Text size="sm" c="dimmed">{t("history.hint")}</Text>
      {history.map((record) => (
        <Entry key={record.idempotencyKey} record={record} />
      ))}
    </Stack>
  );
};
