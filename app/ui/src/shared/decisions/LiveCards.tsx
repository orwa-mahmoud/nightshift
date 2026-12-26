import { ERROR_CODES } from "@contracts/api";
import { DECISION_STATES } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { Affix, Alert, Badge, Button, CloseButton, Group, Paper, ScrollArea, Stack, Text, Textarea } from "@mantine/core";
import { IconBell } from "@tabler/icons-react";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { ApiError } from "../api/client";
import { useFailureText } from "../api/failure";
import { reportError } from "../api/report-error";
import type { ProjectDecision } from "./answer";
import { ANSWER_COLOURS, CORRECTIONS, decisionKey, STATE_COLOURS } from "./answer";
import { Blocks } from "../markdown/Blocks";
import { InlineText } from "../markdown/InlineText";
import { parseBlocks, plainWords } from "../markdown/parse";
import { PlanPicker } from "../plans/PlanPicker";
import { FormsGoWith, GONE_WITH } from "../ui/held-words";
import { useUnsaved } from "../ui/use-unsaved";
import { useWho } from "../who";
import type { CardAnswer } from "./ask-owner";
import { answerOnce, useCardDecisions } from "./ask-owner";
import { refreshDecisions } from "./refresh";
import { clockOf, SECOND_MS } from "@core/time";

const CARD_WIDTH = 380;
/** How tall a card's question grows before it scrolls. */
const QUESTION_HEIGHT = 160;

const canNotify = (): boolean => typeof Notification !== "undefined";

/** Shows the browser's own notification. A phone's browser has the name and refuses to make one from a page; the card itself still says it. */
const notify = (title: string, options: NotificationOptions): void => {
  try {
    new Notification(title, options);
  } catch (error) {
    reportError(error, "decision.notification");
  }
};

interface Press {
  readonly answer: CardAnswer;
  readonly note: string;
  /** Names this press, so sending it again after a lost acknowledgement counts once. */
  readonly submission: string;
  readonly plan: string;
  readonly draft: boolean;
}

/** How a card's time stands: counting down, or out of time under the shift's rule. */
const Standing = ({ decision, now }: Readonly<{ decision: ProjectDecision; now: number }>) => {
  const { t } = useTranslation(NAMESPACES.decisions);
  const card = decision.ask;
  if (card === null) return null;
  const left = Math.ceil((card.until * SECOND_MS - now) / SECOND_MS);
  if (left > 0) {
    return (
      // The cards are read out as they arrive; the seconds are not.
      <Badge variant="light" data-testid="card-countdown" aria-live="off">
        {t("live.left", { time: clockOf(left) })}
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
  const failureText = useFailureText();
  const unsaved = useUnsaved(onDismiss);
  const queryClient = useQueryClient();
  const who = useWho();
  const [words, setWords] = useState("");
  const [lost, setLost] = useState(false);
  /** Whether an answer in words was sent with none. */
  const [wordless, setWordless] = useState(false);
  /** Where a reject of a finished shift puts the correction; empty until chosen. */
  const [correction, setCorrection] = useState<"plan" | "draft" | "">("");
  const [plan, setPlan] = useState("");
  const [askedWhere, setAskedWhere] = useState(false);
  /** Whether a reject into a plan was sent with no plan named. */
  const [planless, setPlanless] = useState(false);
  const open = decision.state === DECISION_STATES.open;
  const asksWhere = decision.shiftFinished === true;
  const send = useMutation({
    mutationFn: (press: Press) => answerOnce(decision.projectId, decision.id, press.answer, press.note, press.submission, press.plan, press.draft),
    onSuccess: () => refreshDecisions(queryClient, decision.projectId),
    onError: (error) => {
      if (error instanceof ApiError && error.code === ERROR_CODES.decisionAnswered) {
        setLost(true);
        void refreshDecisions(queryClient, decision.projectId);
        return;
      }
      reportError(error, "decision.answer");
    },
  });
  const press = (answer: CardAnswer, note: string, intoPlan = "", intoDraft = false) => { send.mutate({ answer, note, submission: crypto.randomUUID(), plan: intoPlan, draft: intoDraft }); };
  const reject = () => {
    if (!asksWhere) {
      press("reject", words.trim());
      return;
    }
    setAskedWhere(true);
    const noPlan = correction === "plan" && plan.trim() === "";
    setPlanless(noPlan);
    if (correction === "" || noPlan) return;
    press("reject", words.trim(), correction === "plan" ? plan.trim() : "", correction === "draft");
  };
  const failed = send.error !== null && !lost;
  const late = open && decision.ask !== null && decision.ask.onTimeout === "default" && decision.ask.until * SECOND_MS <= now;

  return (
    <Paper withBorder shadow="md" radius="md" p="md" w={CARD_WIDTH} maw="calc(100vw - 2rem)" role="group" aria-label={plainWords(decision.title)} data-testid="live-card" data-decision={decision.id}>
      <Stack gap="xs">
        <Group justify="space-between" wrap="nowrap" align="flex-start" gap="xs">
          <Text size="xs" c="dimmed" style={{ overflowWrap: "anywhere" }}>
            {decision.projectName}
            {decision.shift === "" ? "" : ` · ${decision.shift}`}
          </Text>
          <Group gap={4} wrap="nowrap">
            {open ? <Standing decision={decision} now={now} /> : <Badge variant="light" color={STATE_COLOURS[decision.state]}>{t(`state.${decision.state}`)}</Badge>}
            <CloseButton size="sm" aria-label={t("live.dismiss")} onClick={open ? unsaved.close : onDismiss} />
          </Group>
        </Group>
        <Text fw={600} size="sm" style={{ overflowWrap: "anywhere" }}>
          <InlineText text={decision.title} />
        </Text>
        {decision.text !== "" && (
          <ScrollArea.Autosize mah={QUESTION_HEIGHT} type="auto" offsetScrollbars="present">
            <Blocks blocks={parseBlocks(decision.text)} />
          </ScrollArea.Autosize>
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
            <Textarea aria-label={t("live.words")} placeholder={t("live.words")} value={words} onChange={(event) => { setWords(event.currentTarget.value); setWordless(false); unsaved.setTyped(event.currentTarget.value.trim() !== ""); }} error={wordless && t("answer.wordsNeeded")} autosize minRows={1} maxRows={4} />
            {asksWhere && askedWhere && (
              <Stack gap={4}>
                <Group gap="xs" role="group" aria-label={t("answer.correction")}>
                  {CORRECTIONS.map((value) => (
                    <Button key={value} size="xs" variant={value === correction ? "light" : "default"} aria-pressed={value === correction} onClick={() => { setCorrection(value); if (value === "draft") setPlan(""); }}>
                      {t(`answer.${value === "plan" ? "toPlan" : "toDraft"}`)}
                    </Button>
                  ))}
                </Group>
                {correction === "plan" && (
                  <PlanPicker projectId={decision.projectId} label={t("answer.planForCorrection")} value={plan} onChange={setPlan} />
                )}
                {correction === "plan" && planless && plan.trim() === "" && (
                  <Text size="xs" c="red" role="alert">{t("answer.planNeeded")}</Text>
                )}
                {correction === "" && (
                  <Text size="xs" c="red" role="alert">{t("answer.correctionNeeded")}</Text>
                )}
              </Stack>
            )}
            <Group gap="xs" justify="flex-end">
              <Button size="xs" variant="light" color={ANSWER_COLOURS.reject} disabled={send.isPending} onClick={reject}>
                {t("live.reject")}
              </Button>
              <Button size="xs" variant="default" disabled={send.isPending} onClick={() => { if (words.trim() === "") setWordless(true); else press("answer", words.trim()); }}>
                {t("live.send")}
              </Button>
              <Button size="xs" color={ANSWER_COLOURS.approve} loading={send.isPending} onClick={() => { press("approve", words.trim()); }}>
                {t("live.approve")}
              </Button>
            </Group>
            {failed && (
              <Group gap="xs" justify="space-between" wrap="nowrap">
                <Text size="xs" c="red" role="alert">
                  {failureText(send.error)}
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
            {decision.by === "" ? t(`state.${decision.state}`) : t("live.answeredBy", { state: t(`state.${decision.state}`), who: who(decision) })}
            {decision.answer === "" ? "" : ` · ${decision.answer}`}
            {decision.followUp ? ` · ${t("live.followUp")}` : ""}
          </Text>
        )}
      </Stack>
      {unsaved.question}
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
      for (const decision of arrived) notify(t("live.notification", { project: decision.projectName }), { body: plainWords(decision.title), tag: decisionKey(decision) });
    }
    // Only a decision that just arrived starts this: `freshKey` names exactly those.
  }, [freshKey]);

  const cards = decisions.filter((decision) => !dismissed.has(decisionKey(decision)) && (decision.state === DECISION_STATES.open || seen.has(decisionKey(decision))));
  const counting = cards.some((decision) => decision.state === DECISION_STATES.open && decision.ask !== null && decision.ask.until * SECOND_MS > now);

  useEffect(() => {
    if (!counting) return undefined;
    // The clock stood still while no card counted down.
    setNow(Date.now());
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
        <FormsGoWith value={GONE_WITH.tab}>
          {cards.map((decision) => (
            <Card key={decisionKey(decision)} decision={decision} now={now} onDismiss={() => { setDismissed((before) => new Set([...before, decisionKey(decision)])); }} />
          ))}
        </FormsGoWith>
      </Stack>
    </Affix>
  );
};
