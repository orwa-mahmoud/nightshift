import type { PendingAsk, PermissionDecision, TranscriptEntry } from "@contracts/chat";
import { PERMISSION_DECISIONS } from "@contracts/chat";
import { NAMESPACES, QUERY_KEYS } from "@core/constants";
import { Button, Code, Group, Paper, Radio, Stack, Text, Textarea } from "@mantine/core";
import { useAgentTitle } from "@shared/agents/use-agents";
import { reportUnexplained, useFailureText } from "@shared/api/failure";
import { useFormat } from "@shared/format";
import { StateView } from "@shared/ui/StateView";
import { useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { IconMessageQuestion, IconTerminal2 } from "@tabler/icons-react";
import { AskFrame } from "@shared/approval/AskFrame";
import { answerAsk } from "@shared/chat/api";
import { toolName } from "./chat-thread";
import { ReadAloudButton } from "./voice/ReadAloud";

const ICON = 16;

/** One turn of the conversation; an agent's finished reply, named by `readKey`, can be read aloud. */
export const Entry = ({ entry, host, readKey }: Readonly<{ entry: TranscriptEntry; host: string; readKey?: string }>) => {
  const { t } = useTranslation(NAMESPACES.chat);
  const format = useFormat();
  const agentTitle = useAgentTitle();
  if (entry.kind === "note") {
    return (
      <Text size="xs" c="dimmed" data-testid="chat-note">
        {entry.text}
      </Text>
    );
  }
  const person = entry.role === "person";
  return (
    <Paper p="xs" radius="md" withBorder={!person} {...(person ? { bg: "var(--mantine-primary-color-light)" } : {})} data-testid={`chat-${entry.role}`}>
      <Group justify="space-between" gap="xs" wrap="nowrap">
        <Text size="xs" c="dimmed">
          {person ? t("you") : t("agent", { host: agentTitle(entry.host ?? host) })} · {format.dateTime(entry.at)}
        </Text>
        {!person && readKey !== undefined && <ReadAloudButton readKey={readKey} text={entry.text} />}
      </Group>
      <Text size="sm" dir="auto" style={{ whiteSpace: "pre-wrap", overflowWrap: "anywhere" }}>
        {entry.text}
      </Text>
    </Paper>
  );
};

/** What an agent wants to do, as a person reads it: a command as it would run under what the agent says of it, anything else by its fields. */
const Asked = ({ input }: Readonly<{ input: PendingAsk["input"] }>) => {
  const { command, description, ...rest } = { ...(input as Readonly<Record<string, unknown>>) };
  const isCommand = typeof command === "string";
  const fields = isCommand ? rest : input;
  return (
    <>
      {isCommand && typeof description === "string" && <Text size="sm">{description}</Text>}
      {isCommand && (
        <Code block dir="ltr" style={{ maxHeight: 160, overflow: "auto", whiteSpace: "pre-wrap", overflowWrap: "anywhere" }}>
          {command}
        </Code>
      )}
      {(!isCommand || Object.keys(rest).length > 0) && (
        <Code block dir="ltr" style={{ maxHeight: 160, overflow: "auto" }}>
          {JSON.stringify(fields, null, 2)}
        </Code>
      )}
    </>
  );
};

type Question = NonNullable<PendingAsk["questions"]>[number];

/** One question: the answers its agent offers, or a field for the person's own words when it offers none. */
const QuestionField = ({ question: { question, options }, answer, onAnswer }: Readonly<{ question: Question; answer: string; onAnswer: (answer: string) => void }>) => {
  const { t } = useTranslation(NAMESPACES.chat);
  const asked = <span dir="auto">{question}</span>;
  if (options.length === 0) return <Textarea label={asked} placeholder={t("ask.write")} value={answer} onChange={(event) => { onAnswer(event.currentTarget.value); }} dir={answer === "" ? undefined : "auto"} autosize minRows={1} maxRows={6} />;
  return (
    <Radio.Group label={asked} value={answer} onChange={onAnswer}>
      <Stack gap={4} mt={4}>
        {options.map((option) => (
          <Radio key={option} value={option} label={<span dir="auto">{option}</span>} />
        ))}
      </Stack>
    </Radio.Group>
  );
};

/** A permission or a question the agent waits on, answered in place. */
export const AskCard = ({ sessionId, ask, agent }: Readonly<{ sessionId: string; ask: PendingAsk; agent: string }>) => {
  const { t } = useTranslation(NAMESPACES.chat);
  const failure = useFailureText();
  const queryClient = useQueryClient();
  const [chosen, setChosen] = useState<Record<string, string>>({});
  const [error, setError] = useState<string | null>(null);
  /** The answer on its way, so a second press sends nothing twice. */
  const [sent, setSent] = useState<PermissionDecision | null>(null);
  const send = (decision: PermissionDecision) => {
    setError(null);
    setSent(decision);
    answerAsk(sessionId, { requestId: ask.requestId, decision, ...(ask.questions !== null && decision === PERMISSION_DECISIONS.allow ? { answers: chosen } : {}) }).then(
      () => void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.chatSession(sessionId) }),
      (cause: unknown) => {
        reportUnexplained(cause, "chat.answer");
        setError(failure(cause));
        setSent(null);
      },
    );
  };
  const answer = (decision: PermissionDecision) => ({ loading: sent === decision, disabled: sent !== null, onClick: () => { send(decision); } });
  const questions = ask.questions;
  const isUnanswered = questions?.some(({ question }) => (chosen[question] ?? "").trim() === "") === true;
  return (
    <AskFrame
      testId="chat-ask"
      icon={questions === null ? <IconTerminal2 size={ICON} aria-hidden /> : <IconMessageQuestion size={ICON} aria-hidden />}
      covers={questions === null ? t("ask.covers", { agent }) : t("ask.question", { agent })}
      answers={
        <>
          <Button size="sm" variant="default" {...answer(PERMISSION_DECISIONS.deny)}>
            {questions === null ? t("ask.deny") : t("ask.skip")}
          </Button>
          <Button size="sm" {...answer(PERMISSION_DECISIONS.allow)} disabled={sent !== null || isUnanswered}>
            {questions === null ? t("ask.allow") : t("ask.answer")}
          </Button>
        </>
      }
      foot={error !== null && <StateView state={{ kind: "failed", message: error }} />}
    >
      <Stack gap="xs">
        {questions === null && <Text fw={600}>{t("ask.permission", { tool: toolName(ask.tool) ?? t("tools.unnamed") })}</Text>}
        {questions === null ? (
          <Asked input={ask.input} />
        ) : (
          questions.map((question) => (
            <QuestionField key={question.question} question={question} answer={chosen[question.question] ?? ""} onAnswer={(answer) => { setChosen((now) => ({ ...now, [question.question]: answer })); }} />
          ))
        )}
        {isUnanswered && (
          <Text size="xs" c="dimmed">
            {t("ask.answerEach")}
          </Text>
        )}
      </Stack>
    </AskFrame>
  );
};
