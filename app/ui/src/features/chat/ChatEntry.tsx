import type { PendingAsk, TranscriptEntry } from "@contracts/chat";
import { PERMISSION_DECISIONS } from "@contracts/chat";
import { NAMESPACES, QUERY_KEYS } from "@core/constants";
import { Button, Code, Group, Paper, Radio, Stack, Text } from "@mantine/core";
import { useAgentTitle } from "@shared/agents/use-agents";
import { reportUnexplained, useFailureText } from "@shared/api/failure";
import { useFormat } from "@shared/format";
import { StateView } from "@shared/ui/StateView";
import { useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { answerAsk } from "@shared/chat/api";
import { ReadAloudButton } from "./voice/ReadAloud";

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
      <Text size="sm" style={{ whiteSpace: "pre-wrap" }}>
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

/** A permission or a question the agent waits on, answered in place. */
export const AskCard = ({ sessionId, ask, agent }: Readonly<{ sessionId: string; ask: PendingAsk; agent: string }>) => {
  const { t } = useTranslation(NAMESPACES.chat);
  const failure = useFailureText();
  const queryClient = useQueryClient();
  const [chosen, setChosen] = useState<Record<string, string>>({});
  const [error, setError] = useState<string | null>(null);
  const send = (decision: "allow" | "deny") => {
    setError(null);
    answerAsk(sessionId, { requestId: ask.requestId, decision, ...(ask.questions !== null && decision === PERMISSION_DECISIONS.allow ? { answers: chosen } : {}) }).then(
      () => void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.chatSession(sessionId) }),
      (cause: unknown) => {
        reportUnexplained(cause, "chat.answer");
        setError(failure(cause));
      },
    );
  };
  const questions = ask.questions;
  return (
    <Paper p="sm" radius="md" withBorder style={{ borderColor: "var(--mantine-color-orange-5)" }} data-testid="chat-ask">
      <Stack gap="xs">
        <Text size="sm" fw={600}>
          {questions === null ? t("ask.permission", { agent, tool: ask.tool }) : t("ask.question", { agent })}
        </Text>
        {questions === null ? (
          <Asked input={ask.input} />
        ) : (
          questions.map((question) => (
            <Radio.Group key={question.question} label={question.question} value={chosen[question.question] ?? null} onChange={(value) => { setChosen({ ...chosen, [question.question]: value }); }}>
              <Stack gap={4} mt={4}>
                {question.options.map((option) => (
                  <Radio key={option} value={option} label={option} />
                ))}
              </Stack>
            </Radio.Group>
          ))
        )}
        <Group justify="flex-end" gap="xs">
          <Button size="xs" variant="default" onClick={() => { send(PERMISSION_DECISIONS.deny); }}>
            {t("ask.deny")}
          </Button>
          <Button size="xs" onClick={() => { send(PERMISSION_DECISIONS.allow); }} disabled={questions?.some((question) => chosen[question.question] === undefined) === true}>
            {questions === null ? t("ask.allow") : t("ask.answer")}
          </Button>
        </Group>
        {error !== null && <StateView state={{ kind: "failed", message: error }} />}
      </Stack>
    </Paper>
  );
};
