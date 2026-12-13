import { ERROR_CODES } from "@contracts/api";
import { DECISION_STATES } from "@contracts/plans";
import { NAMESPACES, QUERY_KEYS } from "@core/constants";
import { Affix, Alert, Badge, Button, CloseButton, Group, Paper, Stack, Text, Textarea } from "@mantine/core";
import { IconBell } from "@tabler/icons-react";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { ApiError, errorCodeOf } from "../api/client";
import { reportError } from "../api/report-error";
import type { ProjectDecision } from "./answer";
import { ANSWER_COLOURS, decisionKey, STATE_COLOURS } from "./answer";
import { Inlines } from "../markdown/Blocks";
import { parseInline, plainText } from "../markdown/parse";
import type { CardAnswer } from "./ask-owner";
import { answerOnce, useCardDecisions } from "./ask-owner";

const SECOND_MS = 1000;
const MINUTE_S = 60;
const CARD_WIDTH = 380;

/** The time left as minutes and seconds, such as 4:07. */
const clock = (seconds: number): string => `${String(Math.floor(seconds / MINUTE_S))}:${String(seconds % MINUTE_S).padStart(2, "0")}`;

const canNotify = (): boolean => typeof Notification !== "undefined";

interface Press {
  readonly answer: CardAnswer;
  readonly note: string;
  /** Names this press, so sending it again after a lost acknowledgement counts once. */
  readonly submission: string;
}

/** How a card's time stands: counting down, or out of time under the run's rule. */
const Standing = ({ decision, now }: Readonly<{ decision: ProjectDecision; now: number }>) => {
  const { t } = useTranslation(NAMESPACES.decisions);
  const card = decision.ask;
  if (card === null) return null;
  const left = Math.ceil((card.until * SECOND_MS - now) / SECOND_MS);
  if (left > 0) {
    return (
      <Badge variant="light" data-testid="card-countdown" aria-label={t("live.left", { time: clock(left) })}>
        {t("live.left", { time: clock(left) })}
      </Badge>
    );
  }
  return (
    <Badge variant="light" color="orange" data-testid="card-timeout" data-rule={card.onTimeout}>
      {t(`live.timedOut.${card.onTimeout}`)}
    </Badge>
  );
};

const Card = ({ decision, now, onDismiss }: Readonly<{ decision: ProjectDecision; now: number; onDismiss: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.decisions);
  const { t: tCommon } = useTranslation();
  const queryClient = useQueryClient();
  const [words, setWords] = useState("");
  const [lost, setLost] = useState(false);
  const open = decision.state === DECISION_STATES.open;
  const send = useMutation({
    mutationFn: (press: Press) => answerOnce(decision.projectId, decision.id, press.answer, press.note, press.submission),
    onSuccess: () => queryClient.invalidateQueries({ queryKey: QUERY_KEYS.decisions(decision.projectId) }),
    onError: (error) => {
      if (error instanceof ApiError && error.code === ERROR_CODES.decisionAnswered) {
        setLost(true);
        void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.decisions(decision.projectId) });
        return;
      }
      reportError(error, "decision.answer");
    },
  });
  const press = (answer: CardAnswer, note: string) => { send.mutate({ answer, note, submission: crypto.randomUUID() }); };
  const failed = send.error !== null && !lost;
  const late = open && decision.ask !== null && decision.ask.onTimeout === "default" && decision.ask.until * SECOND_MS <= now;

  return (
    <Paper withBorder shadow="md" radius="md" p="md" w={CARD_WIDTH} maw="calc(100vw - 2rem)" role="group" aria-label={plainText(parseInline(decision.title))} data-testid="live-card" data-decision={decision.id}>
      <Stack gap="xs">
        <Group justify="space-between" wrap="nowrap" align="flex-start" gap="xs">
          <Text size="xs" c="dimmed" style={{ overflowWrap: "anywhere" }}>
            {decision.projectName}
            {decision.run === "" ? "" : ` · ${decision.run}`}
          </Text>
          <Group gap={4} wrap="nowrap">
            {open ? <Standing decision={decision} now={now} /> : <Badge variant="light" color={STATE_COLOURS[decision.state]}>{t(`state.${decision.state}`)}</Badge>}
            <CloseButton size="sm" aria-label={t("live.dismiss")} onClick={onDismiss} />
          </Group>
        </Group>
        <Text fw={600} size="sm" style={{ overflowWrap: "anywhere" }}>
          <Inlines inline={parseInline(decision.title)} />
        </Text>
        {decision.text !== "" && (
          <Text size="sm" lineClamp={6} style={{ whiteSpace: "pre-wrap", overflowWrap: "anywhere" }}>
            {decision.text}
          </Text>
        )}
        {lost && (
          <Alert color="yellow" variant="light" data-testid="card-lost">
            {t("live.lost")}
          </Alert>
        )}
        {open ? (
          <>
            {late && (
              <Text size="xs" c="dimmed">
                {t("live.lateHint")}
              </Text>
            )}
            <Textarea aria-label={t("live.words")} placeholder={t("live.words")} value={words} onChange={(event) => { setWords(event.currentTarget.value); }} autosize minRows={1} maxRows={4} />
            <Group gap="xs" justify="flex-end">
              <Button size="xs" variant="light" color={ANSWER_COLOURS.reject} disabled={send.isPending} onClick={() => { press("reject", words.trim()); }}>
                {t("live.reject")}
              </Button>
              <Button size="xs" variant="default" disabled={send.isPending || words.trim() === ""} onClick={() => { press("answer", words.trim()); }}>
                {t("live.send")}
              </Button>
              <Button size="xs" color={ANSWER_COLOURS.approve} loading={send.isPending} onClick={() => { press("approve", words.trim()); }}>
                {t("live.approve")}
              </Button>
            </Group>
            {failed && (
              <Group gap="xs" justify="space-between" wrap="nowrap">
                <Text size="xs" c="red" role="alert">
                  {tCommon(`errors.${errorCodeOf(send.error)}`)}
                </Text>
                {/* The same press again, under the same name, so it can only count once. */}
                <Button size="compact-xs" variant="subtle" onClick={() => { send.mutate(send.variables); }}>
                  {t("live.retry")}
                </Button>
              </Group>
            )}
          </>
        ) : (
          <Text size="sm" data-testid="card-answered">
            {decision.by === "" ? t(`state.${decision.state}`) : t("live.answeredBy", { state: t(`state.${decision.state}`), who: decision.by })}
            {decision.answer === "" ? "" : ` · ${decision.answer}`}
            {decision.followUp ? ` · ${t("live.followUp")}` : ""}
          </Text>
        )}
      </Stack>
    </Paper>
  );
};

/**
 * The decisions a running shift put to the owner, as cards over whatever screen is open: each
 * with its question, the time left, and Approve, Reject or an answer in words. A card stays
 * after it is answered, by this window or another, until it is dismissed, so everyone looking
 * sees the answer that took effect.
 */
export const LiveCards = () => {
  const { t } = useTranslation(NAMESPACES.decisions);
  const decisions = useCardDecisions();
  const [now, setNow] = useState(() => Date.now());
  const [seen, setSeen] = useState<ReadonlySet<string>>(new Set());
  const [dismissed, setDismissed] = useState<ReadonlySet<string>>(new Set());
  const [permission, setPermission] = useState(() => (canNotify() ? Notification.permission : "denied"));
  const openKeys = decisions.filter((decision) => decision.state === DECISION_STATES.open).map(decisionKey);
  const fresh = openKeys.filter((key) => !seen.has(key));
  const freshKey = fresh.join("|");

  useEffect(() => {
    if (freshKey === "") return;
    const arrived = decisions.filter((decision) => fresh.includes(decisionKey(decision)));
    setSeen((before) => new Set([...before, ...fresh]));
    // The browser's own notification, when this window is not the one in front.
    if (document.hidden && canNotify() && Notification.permission === "granted") {
      for (const decision of arrived) new Notification(t("live.notification", { project: decision.projectName }), { body: decision.title, tag: decisionKey(decision) });
    }
    // Only a decision that just arrived starts this: `freshKey` names exactly those.
  }, [freshKey]);

  const cards = decisions.filter((decision) => !dismissed.has(decisionKey(decision)) && (decision.state === DECISION_STATES.open || seen.has(decisionKey(decision))));
  const counting = cards.some((decision) => decision.state === DECISION_STATES.open && decision.ask !== null && decision.ask.until * SECOND_MS > now);

  useEffect(() => {
    if (!counting) return undefined;
    const timer = window.setInterval(() => { setNow(Date.now()); }, SECOND_MS);
    return () => { window.clearInterval(timer); };
  }, [counting]);

  if (cards.length === 0) return null;
  return (
    <Affix position={{ bottom: 16, right: 16 }} zIndex={300}>
      <Stack gap="sm" align="flex-end" style={{ maxHeight: "calc(100vh - 2rem)", overflowY: "auto" }} data-testid="live-cards" aria-live="polite">
        {permission === "default" && (
          <Button size="compact-xs" variant="default" leftSection={<IconBell size={14} />} onClick={() => void Notification.requestPermission().then(setPermission)}>
            {t("live.notify")}
          </Button>
        )}
        {cards.map((decision) => (
          <Card key={decisionKey(decision)} decision={decision} now={now} onDismiss={() => { setDismissed((before) => new Set([...before, decisionKey(decision)])); }} />
        ))}
      </Stack>
    </Affix>
  );
};
