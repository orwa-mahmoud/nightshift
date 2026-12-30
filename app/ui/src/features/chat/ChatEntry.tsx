import type { AskReason, PendingAsk, PermissionDecision, TranscriptEntry } from "@contracts/chat";
import { PERMISSION_DECISIONS } from "@contracts/chat";
import { NAMESPACES, QUERY_KEYS } from "@core/constants";
import { Button, Code, Group, Paper, Radio, Stack, Text, Textarea } from "@mantine/core";
import { useAgentTitle } from "@shared/agents/use-agents";
import { reportUnexplained, useFailureText } from "@shared/api/failure";
import { useFormat } from "@shared/format";
import { StateView } from "@shared/ui/StateView";
import { useQueryClient } from "@tanstack/react-query";
import { type ReactNode, useState } from "react";
import { useTranslation } from "react-i18next";
import { IconMessageQuestion, IconTerminal2 } from "@tabler/icons-react";
import { AskFrame } from "@shared/approval/AskFrame";
import { answerAsk } from "@shared/chat/api";
import { CallFields, EditLines, fieldsOf } from "./CallInput";
import { diffLines, editOf, toolKind } from "./tool-call";
import { useToolName } from "./use-tool-name";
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

/** How tall each part of what an agent asks for grows before it scrolls, so the answers stay in sight. */
const ASKED_MAX_HEIGHT = 160;

/** The fields an edit's lines already show. */
const EDIT_FIELDS: ReadonlySet<string> = new Set(["file_path", "path", "notebook_path", "old_string", "new_string", "content", "new_source"]);

/** Whether a call changes one file by lines it names; several edits in one call are told by their fields. */
const isShownAsLines = (call: Readonly<{ name: string; input: unknown }>): boolean => {
  const { file, before, after } = editOf(call.input);
  return toolKind(call) === "edit" && file !== "" && diffLines(before, after).length > 0;
};

/** What an agent wants to do, as a person reads it: a command as it would run under what the agent says of it, an edit by its lines, anything else by its fields. */
const Asked = ({ tool, input }: Readonly<{ tool: string; input: PendingAsk["input"] }>) => {
  const fields = fieldsOf(input) ?? {};
  if (isShownAsLines({ name: tool, input })) {
    const more = Object.fromEntries(Object.entries(fields).filter(([name]) => !EDIT_FIELDS.has(name)));
    return (
      <>
        <EditLines input={input} maxHeight={ASKED_MAX_HEIGHT} />
        {Object.keys(more).length > 0 && <CallFields input={more} maxHeight={ASKED_MAX_HEIGHT} />}
      </>
    );
  }
  const { command, description, ...rest } = fields;
  const isCommand = typeof command === "string";
  return (
    <>
      {isCommand && typeof description === "string" && <Text size="sm">{description}</Text>}
      {isCommand && (
        <Code block dir="ltr" style={{ maxHeight: ASKED_MAX_HEIGHT, overflow: "auto", whiteSpace: "pre-wrap", overflowWrap: "anywhere" }}>
          {command}
        </Code>
      )}
      {(!isCommand || Object.keys(rest).length > 0) && <CallFields input={isCommand ? rest : input} maxHeight={ASKED_MAX_HEIGHT} />}
    </>
  );
};

/** The agent's own settings behind a request, the value of each that ends the asking, and where they are changed. */
const Why = ({ agent, reason }: Readonly<{ agent: string; reason: AskReason }>) => {
  const { t } = useTranslation(NAMESPACES.chat);
  return (
    <Stack gap={4} data-testid="ask-reason">
      <Text size="xs" c="dimmed" style={{ overflowWrap: "anywhere" }}>
        {reason.file === null ? t("ask.reasonHeld", { agent }) : t("ask.reason", { agent, file: reason.file })}
      </Text>
      {reason.settings.map(({ name, value, full }) => (
        <Text key={name} size="xs" c="dimmed">
          <Code dir="ltr">{`${name} = "${full}"`}</Code> {value === null ? t("ask.notSet") : t("ask.nowSet", { value })}
        </Text>
      ))}
    </Stack>
  );
};

type Question = NonNullable<PendingAsk["questions"]>[number];

/** The choice that stands for the person's own words; an option the agent offers is named by its place. */
const OWN_WORDS = "own-words";

/**
 * One question: the answers its agent offers, with a choice of the person's own words where the
 * agent takes them, or a field alone when it offers none. Words once written stay while another
 * answer is looked at.
 */
const QuestionField = ({ question: { question, options, other }, onAnswer }: Readonly<{ question: Question; onAnswer: (answer: string) => void }>) => {
  const { t } = useTranslation(NAMESPACES.chat);
  const [picked, setPicked] = useState("");
  const [words, setWords] = useState("");
  const asked = <span dir="auto">{question}</span>;
  const field = (label: Readonly<{ label: ReactNode } | { "aria-label": string }>) => (
    <Textarea
      {...label}
      placeholder={t("ask.write")}
      value={words}
      onChange={(event) => {
        setWords(event.currentTarget.value);
        onAnswer(event.currentTarget.value);
      }}
      dir={words === "" ? undefined : "auto"}
      autosize
      minRows={1}
      maxRows={6}
    />
  );
  if (options.length === 0) return field({ label: asked });
  const pick = (choice: string) => {
    setPicked(choice);
    onAnswer(choice === OWN_WORDS ? words : (options[Number(choice)] ?? ""));
  };
  return (
    <Stack gap="xs">
      <Radio.Group label={asked} value={picked} onChange={pick}>
        <Stack gap={4} mt={4}>
          {options.map((option, index) => (
            <Radio key={option} value={String(index)} label={<span dir="auto">{option}</span>} />
          ))}
          {other && <Radio value={OWN_WORDS} label={t("ask.other")} />}
        </Stack>
      </Radio.Group>
      {picked === OWN_WORDS && field({ "aria-label": t("ask.write") })}
    </Stack>
  );
};

/** A permission or a question the agent waits on, answered in place. */
export const AskCard = ({ sessionId, ask, agent }: Readonly<{ sessionId: string; ask: PendingAsk; agent: string }>) => {
  const { t } = useTranslation(NAMESPACES.chat);
  const nameOf = useToolName();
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
        {questions === null && <Text fw={600}>{t("ask.permission", { tool: nameOf(ask.tool) })}</Text>}
        {questions === null ? (
          <Asked tool={ask.tool} input={ask.input} />
        ) : (
          questions.map((question) => (
            <QuestionField key={question.question} question={question} onAnswer={(answer) => { setChosen((now) => ({ ...now, [question.question]: answer })); }} />
          ))
        )}
        {ask.reason != null && <Why agent={agent} reason={ask.reason} />}
        {isUnanswered && (
          <Text size="xs" c="dimmed">
            {t("ask.answerEach")}
          </Text>
        )}
      </Stack>
    </AskFrame>
  );
};
