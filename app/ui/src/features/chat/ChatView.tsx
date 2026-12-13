import { EFFORT_SUPPORT } from "@contracts/agents";
import type { ChangeSessionRequest, ChatSessionSummary, PendingAsk, SessionPurpose, TranscriptEntry } from "@contracts/chat";
import { ATTACHMENT_KINDS, CHAT_PATHS, PERMISSION_DECISIONS, RECORD_ATTACHMENTS, SESSION_PURPOSES, SESSION_STATES } from "@contracts/chat";
import type { RunSummary } from "@contracts/runs";
import { RUN_ROLES, RUN_STATES } from "@contracts/runs";
import { DEFAULT_TOOL_DENSITY, MODEL_ROLES, modelConnectionKey, TOOL_DENSITIES } from "@contracts/settings";
import { NAMESPACES, QUERY_KEYS } from "@core/constants";
import { ActionIcon, Alert, Badge, Button, Code, FileButton, Group, Loader, Modal, Paper, Radio, ScrollArea, SegmentedControl, Select, Stack, Text, Textarea, Tooltip } from "@mantine/core";
import { connectionLabel, modelLabel, useAgentTitle, useAgents } from "@shared/agents/use-agents";
import { ModelFlag } from "@shared/agents/ModelFlag";
import { pickable } from "@shared/agents/model-choices";
import { ApiError, sendJson } from "@shared/api/client";
import { useProjectRuns } from "@shared/decisions/ask-owner";
import { useFormat } from "@shared/format";
import { useModelPreferences, useSettings, useUpdateSettings } from "@shared/settings/use-settings";
import { StateView } from "@shared/ui/StateView";
import { IconExternalLink, IconLayoutSidebarRight, IconMaximize, IconPaperclip, IconPlayerStop, IconX } from "@tabler/icons-react";
import { useQueryClient } from "@tanstack/react-query";
import { type ClipboardEvent, type DragEvent, type KeyboardEvent, type ReactNode, useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { answerAsk, attachRecord, changeSession, refusedAttachments, rewindSession, sendMessage, startSession, stopSession, uploadAttachment, useSessions } from "@shared/chat/api";
import { composeMessage, excerptOf, type ReplyTarget } from "@shared/chat/quoting";
import { contextOf, shareOf, switchCheck, windowFor } from "@shared/chat/context";
import { ContextRing } from "./ContextRing";
import { ACTION_KINDS } from "@contracts/catalog";
import { textArgument } from "@shared/catalog/catalog";
import { useAction } from "@shared/catalog/context";
import { DraftAttachmentList, type DraftAttachments, useDraftAttachments } from "./attachments";
import { type RecordChoice, RecordMenu } from "./RecordMenu";
import { QueueLine, useQueueActions } from "./QueueLine";
import { SessionCharacter } from "./SessionCharacter";
import { Thread } from "./Thread";
import { threadOf } from "./chat-thread";
import { useLiveSession } from "./use-live-session";
import { SESSION_STATE_COLORS } from "./session-state";
import { withKeys } from "@shared/ui/keys";
import { DictationButton, DictationStatus, withWords } from "./voice/Dictation";
import { ReadAloudButton, ReadingBar, readKeyOf, useAutoRead } from "./voice/ReadAloud";
import { useDictation } from "./voice/use-dictation";

/** Where a conversation is shown; it moves between them without losing anything. */
export type ChatPlace = "panel" | "page" | "window";

const useFailure = () => {
  const { t } = useTranslation();
  return useCallback((cause: unknown) => (cause instanceof ApiError ? t(`errors.${cause.code}`) : String(cause)), [t]);
};

/** Whether a drag carries files, as opposed to text or a link. */
const carriesFiles = (event: DragEvent<HTMLElement>): boolean => [...event.dataTransfer.types].includes("Files");

/** One turn of the conversation; an agent's finished reply, named by `readKey`, can be read aloud. */
const Entry = ({ entry, host, readKey }: Readonly<{ entry: TranscriptEntry; host: string; readKey?: string }>) => {
  const { t } = useTranslation(NAMESPACES.chat);
  const format = useFormat();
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
          {person ? t("you") : t("agent", { host: entry.host ?? host })} · {format.dateTime(entry.at)}
        </Text>
        {!person && readKey !== undefined && <ReadAloudButton readKey={readKey} text={entry.text} />}
      </Group>
      <Text size="sm" style={{ whiteSpace: "pre-wrap" }}>
        {entry.text}
      </Text>
    </Paper>
  );
};

/** A permission or a question the agent waits on, answered in place. */
const AskCard = ({ sessionId, ask, agent }: Readonly<{ sessionId: string; ask: PendingAsk; agent: string }>) => {
  const { t } = useTranslation(NAMESPACES.chat);
  const failure = useFailure();
  const queryClient = useQueryClient();
  const [chosen, setChosen] = useState<Record<string, string>>({});
  const [error, setError] = useState<string | null>(null);
  const send = (decision: "allow" | "deny") => {
    setError(null);
    answerAsk(sessionId, { requestId: ask.requestId, decision, ...(ask.questions !== null && decision === PERMISSION_DECISIONS.allow ? { answers: chosen } : {}) }).then(
      () => void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.chatSession(sessionId) }),
      (cause: unknown) => { setError(failure(cause)); },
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
          <Code block dir="ltr" style={{ maxHeight: 160, overflow: "auto" }}>
            {JSON.stringify(ask.input, null, 2)}
          </Code>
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

/** What a conversation runs on: its agent, the connection it reaches a provider through, its model and its effort. */
interface ChatSeat {
  readonly host: string;
  readonly connection: string | null;
  readonly model: string | null;
  readonly effort: string | null;
}

/**
 * The agent, connection, model and effort a conversation runs on; changing one moves the conversation,
 * keeping it. A connection or a model left empty is the agent's own default. The effort is offered as
 * the model takes it, and where an agent has no way to apply one the picker says so instead.
 */
const SeatPicker = ({ seat, projectId, onChange }: Readonly<{ seat: ChatSeat; projectId: string | null; onChange: (change: ChangeSessionRequest) => void }>) => {
  const { t } = useTranslation(NAMESPACES.chat);
  const sessions = useSessions();
  const { agents } = useAgents();
  const title = useAgentTitle();
  const hosts = sessions.data?.hosts ?? [];
  const usable = hosts.filter((candidate) => agents.find((agent) => agent.host === candidate)?.installed ?? true);
  const agent = agents.find((candidate) => candidate.host === seat.host);
  const connection = agent?.connections.find((candidate) => candidate.id === (seat.connection ?? agent.defaultConnection));
  const preferences = useModelPreferences();
  // The models in the person's order for conversations, without the ones hidden or turned off, save the one in use.
  const models = agent === undefined || connection === undefined ? [] : pickable(connection.models, preferences, modelConnectionKey(agent.host, connection.id), { role: MODEL_ROLES.chat, projectId }, [seat.model]);
  const efforts = models.find((model) => model.id === seat.model)?.efforts ?? [];
  const known = [...new Set([...(efforts.length > 0 ? efforts : models.flatMap((model) => model.efforts)), ...(seat.effort === null ? [] : [seat.effort])])];
  const effortSupport = agent?.capabilities.chatEffort ?? EFFORT_SUPPORT.native;
  return (
    <Stack gap={4}>
      <Group gap="xs" grow>
        <Select
          size="xs"
          aria-label={t("host")}
          data={usable.map((value) => ({ value, label: title(value) }))}
          value={seat.host}
          onChange={(value) => { if (value !== null && value !== seat.host) onChange({ host: value }); }}
          allowDeselect={false}
        />
        <Select
          size="xs"
          aria-label={t("connection")}
          placeholder={t("defaultConnection")}
          data={(agent?.connections ?? []).map((candidate) => ({ value: candidate.id, label: connectionLabel(candidate) }))}
          value={seat.connection}
          onChange={(value) => { if (value !== seat.connection) onChange({ connection: value }); }}
          clearable
        />
      </Group>
      <Group gap="xs" grow>
        <Select
          size="xs"
          aria-label={t("model")}
          placeholder={t("defaultModel")}
          data={models.map((model) => ({ value: model.id, label: modelLabel(model) }))}
          value={seat.model}
          onChange={(value) => { if (value !== seat.model) onChange({ model: value }); }}
          searchable
          clearable
        />
        <Select
          size="xs"
          aria-label={t("effort")}
          placeholder={effortSupport === EFFORT_SUPPORT.none ? t("effortInModel") : t("defaultEffort")}
          data={known}
          value={seat.effort}
          onChange={(value) => { if (value !== seat.effort) onChange({ effort: value }); }}
          disabled={effortSupport === EFFORT_SUPPORT.none}
          clearable
        />
      </Group>
      <ModelFlag seat={seat.model === null ? null : { host: seat.host, ...(seat.connection === null ? {} : { connection: seat.connection }), model: seat.model }} />
    </Stack>
  );
};

/** What a message being written answers and quotes. */
interface Attached {
  readonly reply: ReplyTarget | null;
  readonly quotes: readonly string[];
}

const NOTHING_ATTACHED: Attached = { reply: null, quotes: [] };

/** One thing attached to the message being written, with a way to take it off again. */
const AttachedLine = ({ text, removeLabel, onRemove, testId }: Readonly<{ text: string; removeLabel: string; onRemove: () => void; testId: string }>) => (
  <Group gap={4} wrap="nowrap" data-testid={testId}>
    <Text size="xs" c="dimmed" truncate style={{ flex: 1, minWidth: 0 }}>
      {text}
    </Text>
    <ActionIcon size="xs" variant="subtle" color="gray" aria-label={removeLabel} onClick={onRemove}>
      <IconX size={12} />
    </ActionIcon>
  </Group>
);

interface ComposerProps {
  readonly onSend: (text: string, attachments: readonly string[]) => Promise<boolean>;
  readonly busy: boolean;
  readonly blocked?: boolean;
  readonly aside?: ReactNode;
  readonly attached: Attached;
  readonly onAttached: (attached: Attached) => void;
  /** The files and records the message carries. */
  readonly files: DraftAttachments;
  /** The conversation the attachments belong to, once it has started. */
  readonly sessionId: string | null;
  readonly onFiles: (files: readonly File[]) => void;
  /** The way to attach one of the project's records, for a project's conversation. */
  readonly records?: ReactNode;
}

/**
 * Keeps the text until the message is sent, so a failed send loses nothing. Dictated words join the
 * text, to edit before sending. What the message answers and quotes sits above the text, each with
 * a way to take it off, and goes out as the opening of the message. Files dropped on it, pasted
 * into it or picked join the message as they are attached, each shown with how it goes.
 */
const Composer = ({ onSend, busy, blocked = false, aside, attached, onAttached, files, sessionId, onFiles, records }: Readonly<ComposerProps>) => {
  const { t } = useTranslation(NAMESPACES.chat);
  const [text, setText] = useState("");
  const [dragging, setDragging] = useState(false);
  const dictation = useDictation((words) => { setText((current) => withWords(current, words)); });
  const carries = files.items.length > 0;
  const sendable = (text.trim() !== "" || carries) && files.ready && !blocked;
  const send = () => {
    if (!sendable) return;
    void onSend(composeMessage({ ...attached, body: text.trim() }), files.ids).then((sent) => {
      if (!sent) return;
      setText("");
      onAttached(NOTHING_ATTACHED);
      files.clear();
    });
  };
  const onPaste = (event: ClipboardEvent<HTMLTextAreaElement>) => {
    const pasted = [...event.clipboardData.files];
    if (pasted.length === 0 || blocked) return;
    // A screenshot comes as a file alone; words pasted with it still go into the text.
    if (event.clipboardData.getData("text/plain") === "") event.preventDefault();
    onFiles(pasted);
  };
  const onDragOver = (event: DragEvent<HTMLDivElement>) => {
    if (!carriesFiles(event) || blocked) return;
    event.preventDefault();
    setDragging(true);
  };
  const onDrop = (event: DragEvent<HTMLDivElement>) => {
    setDragging(false);
    if (!carriesFiles(event) || blocked) return;
    event.preventDefault();
    onFiles([...event.dataTransfer.files]);
  };
  const onKeyDown = (event: KeyboardEvent<HTMLTextAreaElement>) => {
    if (event.key === "Enter" && !event.shiftKey && !event.nativeEvent.isComposing) {
      event.preventDefault();
      send();
    }
  };
  return (
    <div
      onDragOver={onDragOver}
      onDragLeave={() => { setDragging(false); }}
      onDrop={onDrop}
      data-testid="chat-composer"
      data-dragging={dragging}
      style={dragging ? { outline: "2px dashed var(--mantine-primary-color-filled)", outlineOffset: 2, borderRadius: "var(--mantine-radius-md)" } : undefined}
    >
      {dragging && (
        <Text size="xs" c="dimmed" ta="center" mb={4}>
          {t("attachments.dropHere")}
        </Text>
      )}
      <ReadingBar />
      <DictationStatus dictation={dictation} />
      {(attached.reply !== null || attached.quotes.length > 0) && (
        <Stack gap={2} mb={4} data-testid="chat-attached">
          {attached.reply !== null && (
            <AttachedLine text={t("compose.replyingTo", { excerpt: attached.reply.excerpt })} removeLabel={t("compose.removeReply")} onRemove={() => { onAttached({ ...attached, reply: null }); }} testId="chat-attached-reply" />
          )}
          {withKeys(attached.quotes, (quote) => quote).map(({ key, item: quote }, index) => (
            <AttachedLine
              key={key}
              text={t("compose.quoted", { excerpt: excerptOf(quote) })}
              removeLabel={t("compose.removeQuote")}
              onRemove={() => { onAttached({ ...attached, quotes: attached.quotes.filter((_, at) => at !== index) }); }}
              testId="chat-attached-quote"
            />
          ))}
        </Stack>
      )}
      <DraftAttachmentList files={files} sessionId={sessionId} />
      <Group align="flex-end" gap="xs" wrap="nowrap">
        <Textarea style={{ flex: 1 }} placeholder={t("placeholder")} aria-label={t("placeholder")} value={text} onChange={(event) => { setText(event.currentTarget.value); }} onKeyDown={onKeyDown} onPaste={onPaste} autosize minRows={1} maxRows={8} />
        <FileButton multiple onChange={(picked) => { onFiles(picked); }}>
          {(props) => (
            <Tooltip label={t("attachments.attachFiles")}>
              <ActionIcon {...props} variant="subtle" color="gray" size="lg" aria-label={t("attachments.attachFiles")} disabled={blocked}>
                <IconPaperclip size={18} />
              </ActionIcon>
            </Tooltip>
          )}
        </FileButton>
        {records}
        <DictationButton dictation={dictation} />
        {aside}
        <Button onClick={send} loading={busy} disabled={!sendable}>
          {t("send")}
        </Button>
      </Group>
    </div>
  );
};

interface Props {
  /** The conversation to show; null shows an empty one that starts on the first message. */
  readonly sessionId: string | null;
  readonly place: ChatPlace;
  /** What a new conversation is for, and its project. */
  readonly purpose?: SessionPurpose;
  readonly projectId?: string;
  /** For a run session: the run it is for, when the place that opened it knows. */
  readonly runId?: string;
  readonly onStarted?: (sessionId: string) => void;
  readonly onMove?: (place: ChatPlace, sessionId: string) => void;
}

/** What makes a transcript entry itself: when it was, what kind, and what it says. */
const entryText = (entry: TranscriptEntry): string => `${entry.at ?? ""} ${entry.kind} ${entry.text}`;

/** What a conversation not started yet will start on. */
interface Chosen {
  readonly host: string | null;
  readonly connection: string | null;
  readonly model: string | null;
  readonly effort: string | null;
}

const NOTHING_CHOSEN: Chosen = { host: null, connection: null, model: null, effort: null };

/**
 * The run a new run session is for: the one its place named, the one the person picked while it is
 * still going, or the only one going; null while the person still has to pick.
 */
const runFor = (runId: string | undefined, going: readonly RunSummary[], pickedRun: string | null): string | null => {
  if (runId !== undefined) return runId;
  if (going.some((run) => run.id === pickedRun)) return pickedRun;
  return going.length === 1 ? (going[0]?.id ?? null) : null;
};

/**
 * What a conversation not started yet starts on after `update`. Another agent starts on its own
 * default connection, model and effort; another connection on its own models.
 */
const nextChosen = (chosen: Chosen, update: ChangeSessionRequest): Chosen => {
  if (update.host !== undefined) return { ...NOTHING_CHOSEN, host: update.host };
  if (update.connection !== undefined) return { ...chosen, connection: update.connection, model: null, effort: null };
  return { ...chosen, ...(update.model === undefined ? {} : { model: update.model }), ...(update.effort === undefined ? {} : { effort: update.effort }) };
};

/** The connection a switch lands on: the new agent's default, the connection asked for, or the one the conversation has. */
const destinationConnection = (update: ChangeSessionRequest, session: ChatSessionSummary | null): string | null => {
  if (update.host !== undefined) return null;
  if (update.connection !== undefined) return update.connection;
  return session?.connection ?? null;
};

/** The model a switch lands on: the model asked for, the destination's default when the agent or connection moves, or the one the conversation has. */
const destinationModel = (update: ChangeSessionRequest, moves: boolean, session: ChatSessionSummary | null): string | null => {
  if (update.model !== undefined) return update.model;
  if (moves) return null;
  return session?.model ?? null;
};

/** The conversation's name and state, and the ways to move it to another place or stop it. */
const ChatHeader = ({ session, sessionId, place, purpose, working, onMove, onStop }: Readonly<{
  session: ChatSessionSummary | null;
  sessionId: string | null;
  place: ChatPlace;
  purpose: SessionPurpose;
  working: boolean;
  onMove: ((place: ChatPlace, sessionId: string) => void) | undefined;
  onStop: (sessionId: string) => void;
}>) => {
  const { t } = useTranslation(NAMESPACES.chat);
  return (
    <Group justify="space-between" gap="xs" wrap="nowrap">
      <Group gap="xs" wrap="nowrap" style={{ minWidth: 0 }}>
        <Text fw={600} size="sm" truncate>
          {session?.title ?? t(`purpose.${purpose}`)}
        </Text>
        {session !== null && (
          <Badge size="xs" variant="light" color={SESSION_STATE_COLORS[session.state]}>
            {t(`state.${session.state}`)}
          </Badge>
        )}
        {session?.runId != null && (
          <Badge size="xs" variant="outline" color="gray" data-testid="chat-run">
            {t("run.bound", { run: session.runId })}
          </Badge>
        )}
      </Group>
      {sessionId !== null && (
        <Group gap={2} wrap="nowrap">
          {place !== "panel" && (
            <Tooltip label={t("actions.toPanel")}>
              <ActionIcon variant="subtle" aria-label={t("actions.toPanel")} onClick={() => onMove?.("panel", sessionId)}>
                <IconLayoutSidebarRight size={16} />
              </ActionIcon>
            </Tooltip>
          )}
          {place === "panel" && (
            <Tooltip label={t("actions.fullPage")}>
              <ActionIcon variant="subtle" aria-label={t("actions.fullPage")} onClick={() => onMove?.("page", sessionId)}>
                <IconMaximize size={16} />
              </ActionIcon>
            </Tooltip>
          )}
          {place !== "window" && (
            <Tooltip label={t("actions.popOut")}>
              <ActionIcon variant="subtle" aria-label={t("actions.popOut")} onClick={() => onMove?.("window", sessionId)}>
                <IconExternalLink size={16} />
              </ActionIcon>
            </Tooltip>
          )}
          {working && (
            <Tooltip label={t("actions.stop")}>
              <ActionIcon variant="subtle" color="red" aria-label={t("actions.stop")} onClick={() => { onStop(sessionId); }}>
                <IconPlayerStop size={16} />
              </ActionIcon>
            </Tooltip>
          )}
        </Group>
      )}
    </Group>
  );
};

/** One conversation: its turns, the reply being written, what the agent waits on, and the composer. */
export const ChatView = ({ sessionId, place, purpose = SESSION_PURPOSES.assistant, projectId, runId, onStarted, onMove }: Readonly<Props>) => {
  const { t } = useTranslation(NAMESPACES.chat);
  const failure = useFailure();
  const queryClient = useQueryClient();
  const sessions = useSessions();
  const { detail, events, partial, thinking } = useLiveSession(sessionId);
  const settings = useSettings();
  const updateSettings = useUpdateSettings();
  const density = settings.data?.settings.toolDensity ?? DEFAULT_TOOL_DENSITY;
  const thread = useMemo(() => threadOf(events, partial, thinking), [events, partial, thinking]);
  /** What is still arriving, for the scroll to follow. */
  const streaming = partial + thinking;
  /** What a conversation not started yet will start on. */
  const [chosen, setChosen] = useState<Chosen>(NOTHING_CHOSEN);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  /** What the message being written answers and quotes. */
  const [attached, setAttached] = useState<Attached>(NOTHING_ATTACHED);
  // A run session is about one run. A project alone does not say which, so with several going the person picks.
  const choosesRun = sessionId === null && purpose === SESSION_PURPOSES.run && runId === undefined;
  const projectRuns = useProjectRuns(choosesRun ? (projectId ?? "") : "");
  const going = (projectRuns.data?.runs ?? []).filter((run) => run.role === RUN_ROLES.shift && run.archive === null && run.state !== RUN_STATES.ended);
  const [pickedRun, setPickedRun] = useState<string | null>(null);
  const forRun = runFor(runId, going, pickedRun);
  const needsRun = choosesRun && going.length > 1 && forRun === null;
  const bottom = useRef<HTMLDivElement>(null);
  const session = detail.data?.session ?? null;
  const host = session?.host ?? chosen.host ?? sessions.data?.hosts[0] ?? null;
  const { agents } = useAgents();
  const agentTitle = useAgentTitle();
  const format = useFormat();
  // The room the conversation takes, from what its host reported, against the window that applies.
  const context = useMemo(() => contextOf(events), [events]);
  /** The person's own window for a model on one agent's connection, when they set one or the agent lists one. */
  const ownWindow = (agentHost: string | null, connectionId: string | null, modelId: string | null): number | null => {
    const agent = agents.find((candidate) => candidate.host === agentHost);
    const connection = agent?.connections.find((candidate) => candidate.id === (connectionId ?? agent.defaultConnection));
    return connection?.models.find((model) => model.id === modelId)?.contextWindow ?? null;
  };
  /** Where the conversation sits: on what it was started on, or on what the person chose for it before it starts. */
  const seat = session ?? chosen;
  const modelInUse = seat.model ?? context.model;
  const window = windowFor(ownWindow(host, seat.connection, modelInUse), context.hostWindow, modelInUse);
  const canCompact = agents.find((agent) => agent.host === host)?.capabilities.chatCompact ?? false;
  useAction(
    () => ({
      descriptor: {
        key: "chat.context",
        kind: ACTION_KINDS.read,
        description: "How much room the open conversation has left: the tokens it holds in its model's window, the window and where its size comes from, the share in use, and the parts the agent reports. A figure nobody reported is null.",
        arguments: { type: "object", properties: {}, required: [], additionalProperties: false },
      },
      isAvailable: () => sessionId !== null,
      run: () => ({ used: context.used, window: window?.tokens ?? null, windowSource: window?.source ?? null, share: shareOf(context.used, window), model: modelInUse, parts: context.parts, canCompact }),
    }),
    [sessionId, context, window?.tokens, window?.source, modelInUse, canCompact],
  );
  useAction(
    () => ({
      descriptor: {
        key: "chat.compact",
        kind: ACTION_KINDS.write,
        description: "Ask the open conversation's agent to compact it now: it sums up the conversation so far and carries on from the summary. Only where the agent has a way to.",
        arguments: { type: "object", properties: {}, required: [], additionalProperties: false },
      },
      isAvailable: () => sessionId !== null && canCompact,
      run: async () => {
        if (sessionId === null) throw new Error("no conversation is open");
        await sendJson<undefined>(CHAT_PATHS.compact(sessionId), "POST");
        return { asked: true };
      },
    }),
    [sessionId, canCompact],
  );
  /** A switch held back because what it carries is more than its destination holds. */
  const [heldSwitch, setHeldSwitch] = useState<{ readonly update: ChangeSessionRequest; readonly carried: number; readonly window: number } | null>(null);
  const [startsFresh, setStartsFresh] = useState(false);
  // A conversation that keeps its events is drawn from them; one from before is drawn from its transcript.
  const fromEvents = events.length > 0 || streaming !== "";
  const legacy = withKeys(detail.data?.entries ?? [], entryText);
  const spoken = useMemo(
    () =>
      thread.flatMap((item) =>
        item.kind === "agent" && !item.live && item.text !== "" ? [{ key: item.key, item: { kind: "message", role: "agent", host: null, at: item.at, text: item.text } as const }] : [],
      ),
    [thread],
  );
  const entries = fromEvents ? spoken : legacy;
  const pending = detail.data?.pending ?? [];
  const queue = detail.data?.queue ?? null;
  useQueueActions(sessionId, queue);
  const working = session?.state === SESSION_STATES.working || session?.state === SESSION_STATES.starting;

  useAutoRead(sessionId, entries, detail.data !== undefined);

  useEffect(() => {
    bottom.current?.scrollIntoView({ block: "end" });
  }, [entries.length, thread.length, streaming, pending.length]);

  /** Runs one request, shows its failure in place, and says whether it went through. */
  const run = async (work: () => Promise<unknown>): Promise<boolean> => {
    setError(null);
    setBusy(true);
    try {
      await work();
      return true;
    } catch (cause) {
      setError(failure(cause));
      return false;
    } finally {
      setBusy(false);
    }
  };

  /** The conversation started here before its first message, until the place that shows it opens it by its id. */
  const starting = useRef<Promise<string> | null>(null);
  /** Opens the conversation on first use, once, whether a message or an attachment comes first. */
  const ensureSession = useCallback((): Promise<string> => {
    if (sessionId !== null) return Promise.resolve(sessionId);
    const begin = async (): Promise<string> => {
      try {
        if (host === null) throw new Error("no agent can chat yet");
        const started = await startSession({
          host,
          purpose,
          ...(projectId === undefined ? {} : { projectId }),
          ...(purpose === SESSION_PURPOSES.run && forRun !== null ? { runId: forRun } : {}),
          ...(chosen.connection === null ? {} : { connection: chosen.connection }),
          ...(chosen.model === null ? {} : { model: chosen.model }),
          ...(chosen.effort === null ? {} : { effort: chosen.effort }),
        });
        void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.chatSessions });
        onStarted?.(started.id);
        return started.id;
      } catch (cause) {
        // A start that failed is tried again by the next message or attachment.
        starting.current = null;
        throw cause;
      }
    };
    starting.current ??= begin();
    return starting.current;
  }, [sessionId, host, purpose, projectId, forRun, chosen, queryClient, onStarted]);
  const files = useDraftAttachments(ensureSession, failure);
  /** The conversation the attachments are kept in: the one open, or the one started here for them. */
  const [startedId, setStartedId] = useState<string | null>(null);
  const attachmentSession = sessionId ?? startedId;
  const attachFiles = (picked: readonly File[]) => {
    for (const file of picked) {
      void files.attach({ name: file.name, bytes: file.size, kind: ATTACHMENT_KINDS.upload, record: null, mediaType: file.type }, async (id) => {
        setStartedId(id);
        return uploadAttachment(id, file);
      });
    }
  };
  const attachChoice = (choice: Pick<RecordChoice, "label" | "request">) =>
    files.attach({ name: choice.label, bytes: 0, kind: ATTACHMENT_KINDS.record, record: choice.request.record, mediaType: "" }, async (id) => {
      setStartedId(id);
      return attachRecord(id, choice.request);
    });
  // Records belong to a project: the assistant's conversations have none to attach.
  const recordProject = session?.projectId ?? projectId ?? null;
  const recordRun = session?.runId ?? runId ?? null;
  useAction(
    () => ({
      descriptor: {
        key: "chat.attachRecord",
        kind: ACTION_KINDS.write,
        description:
          "Attach one of the project's records to the message being written in the open conversation: a receipt, a decision, a plan, a run's evidence or a run's shift log. The record stays where it is and goes to the agent by its path when the person sends the message. Name it by its path inside the project, as the run, decision and plan screens name it.",
        arguments: {
          type: "object",
          properties: {
            record: { type: "string", enum: Object.values(RECORD_ATTACHMENTS), description: "Which kind of record it is." },
            path: { type: "string", description: "The record's path inside the project." },
          },
          required: ["record", "path"],
          additionalProperties: false,
        },
      },
      isAvailable: () => recordProject !== null,
      run: async (args) => {
        const record = Object.values(RECORD_ATTACHMENTS).find((candidate) => candidate === args.record);
        const path = textArgument(args.path);
        if (record === undefined) throw new Error(`the record must be one of ${Object.values(RECORD_ATTACHMENTS).join(", ")}, not ${JSON.stringify(args.record)}`);
        if (path === "") throw new Error("name the record by its path inside the project");
        const attached = await attachChoice({ label: path.slice(path.lastIndexOf("/") + 1), request: { record, path } });
        if ("error" in attached) throw new Error(`the ${record} at ${path} could not be attached: ${attached.error}`);
        return attached.attachment;
      },
    }),
    [recordProject, ensureSession],
  );

  const send = (text: string, attachments: readonly string[]) =>
    run(async () => {
      const id = await ensureSession();
      try {
        await sendMessage(id, text, attachments);
      } catch (cause) {
        // Nothing was sent: each attachment that cannot go is marked where the person sees it.
        const refused = refusedAttachments(cause);
        if (refused !== null) files.markRefused(refused);
        throw cause;
      }
      void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.chatSession(id) });
    });

  /**
   * Carries the conversation on from one of the person's earlier messages, as a new conversation
   * that opens in this place. Only the conversation goes back; the one rewound stays in the list.
   */
  const rewind = (seq: number, text: string) =>
    run(async () => {
      if (sessionId === null) throw new Error("no conversation is open");
      const carried = await rewindSession(sessionId, { seq, text });
      void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.chatSessions });
      setAttached(NOTHING_ATTACHED);
      onStarted?.(carried.session.id);
      return carried;
    });
  // A run has one agent: its conversation is never rewound into a second one.
  const rewinds = sessionId !== null && (session?.purpose ?? purpose) !== SESSION_PURPOSES.run;
  useAction(
    () => ({
      descriptor: {
        key: "chat.rewind",
        kind: ACTION_KINDS.write,
        description:
          "Carry the open conversation on from one of the person's own earlier messages, with other words in its place, as a new conversation that opens here. Only the conversation goes back: files, commits and what tools did stay as they are, and the conversation rewound stays in the list. The answer says whether the agent forked its own conversation or was told the history.",
        arguments: {
          type: "object",
          properties: {
            seq: { type: "number", description: "The number, in the conversation, of the person's message to replace." },
            text: { type: "string", description: "The words to send in its place." },
          },
          required: ["seq", "text"],
          additionalProperties: false,
        },
      },
      isAvailable: () => rewinds,
      run: async (args) => {
        if (sessionId === null) throw new Error("no conversation is open");
        const carried = await rewindSession(sessionId, { seq: Number(args.seq), text: String(args.text) });
        void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.chatSessions });
        onStarted?.(carried.session.id);
        return carried;
      },
    }),
    [sessionId, rewinds],
  );

  const change = (update: ChangeSessionRequest) => {
    if (sessionId === null) {
      setChosen(nextChosen(chosen, update));
      return;
    }
    // Before a switch, only what is carried to the destination is weighed against its window.
    const moves = update.host !== undefined || update.connection !== undefined;
    if (moves || update.model !== undefined) {
      const toHost = update.host ?? host;
      const toConnection = destinationConnection(update, session);
      const toModel = destinationModel(update, moves, session);
      const check = switchCheck({ purpose: session?.purpose ?? purpose, change: update, used: context.used, destinationWindow: windowFor(ownWindow(toHost, toConnection, toModel), null, toModel) });
      if (check.kind === "over") {
        setHeldSwitch({ update, carried: check.carried, window: check.window });
        return;
      }
      setStartsFresh(check.kind === "fresh");
    }
    apply(update);
  };

  /** Moves the conversation as asked. */
  const apply = (update: ChangeSessionRequest) => {
    if (sessionId === null) return;
    void run(() => changeSession(sessionId, update)).then((changed) => {
      if (changed) void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.chatSession(sessionId) });
    });
  };

  return (
    <Stack gap="xs" h="100%" style={{ minHeight: 0 }} data-testid="chat-view">
      {/* In the panel, whose header already names the assistant, a conversation shows its heading once it has its own title. */}
      {(place !== "panel" || session !== null) && (
        <ChatHeader session={session} sessionId={sessionId} place={place} purpose={purpose} working={working} onMove={onMove} onStop={(id) => void run(() => stopSession(id))} />
      )}
      {session !== null && <SessionCharacter session={session} onSeat={change} onProblem={(cause) => { setError(failure(cause)); }} />}
      {fromEvents && (
        <SegmentedControl
          size="xs"
          aria-label={t("tools.density.label")}
          value={density}
          onChange={(value) => { updateSettings.mutate({ toolDensity: Object.values(TOOL_DENSITIES).find((candidate) => candidate === value) ?? DEFAULT_TOOL_DENSITY }); }}
          data={Object.values(TOOL_DENSITIES).map((value) => ({ value, label: t(`tools.density.${value}`) }))}
          data-testid="tool-density"
        />
      )}
      {host !== null && (
        <SeatPicker
          seat={{ host, connection: seat.connection, model: seat.model, effort: seat.effort }}
          projectId={session?.projectId ?? projectId ?? null}
          onChange={change}
        />
      )}
      <ScrollArea style={{ flex: 1, minHeight: 0 }} type="auto">
        <Stack gap="xs" pr="xs">
          {entries.length === 0 && thread.length === 0 && streaming === "" && (
            <Text size="sm" c="dimmed">
              {t("empty")}
            </Text>
          )}
          {fromEvents && (
            <Thread
              items={thread}
              sessionId={sessionId}
              host={session?.host ?? ""}
              density={density}
              onQuote={(text) => { setAttached((current) => ({ ...current, quotes: [...current.quotes, text] })); }}
              onReply={(reply) => { setAttached((current) => ({ ...current, reply })); }}
              {...(rewinds ? { onEdit: rewind } : {})}
              {...(onStarted === undefined ? {} : { onOpenSession: onStarted })}
              {...(sessionId === null ? {} : { readKeyOf: (key: string) => readKeyOf(sessionId, key) })}
            />
          )}
          {!fromEvents && legacy.map(({ key, item }) => <Entry key={key} entry={item} host={session?.host ?? ""} {...(sessionId === null ? {} : { readKey: readKeyOf(sessionId, key) })} />)}
          {sessionId !== null && pending.map((ask) => <AskCard key={ask.requestId} sessionId={sessionId} ask={ask} agent={session?.host ?? ""} />)}
          {working && streaming === "" && pending.length === 0 && (
            <Group gap="xs">
              <Loader size="xs" />
              <Text size="xs" c="dimmed">
                {t("working")}
              </Text>
            </Group>
          )}
          <div ref={bottom} />
        </Stack>
      </ScrollArea>
      {choosesRun && going.length > 1 && (
        <Select
          size="xs"
          label={t("run.pick")}
          data={going.map((run) => ({ value: run.id, label: run.title === "" ? run.id : run.title }))}
          value={forRun}
          onChange={setPickedRun}
          allowDeselect={false}
          data-testid="chat-run-pick"
        />
      )}
      {error !== null && <StateView state={{ kind: "failed", message: error }} />}
      {sessionId !== null && queue !== null && <QueueLine sessionId={sessionId} queue={queue} />}
      {startsFresh && (
        <Alert color="blue" variant="light" withCloseButton onClose={() => { setStartsFresh(false); }} role="status" data-testid="switch-fresh">
          {t("context.switch.fresh")}
        </Alert>
      )}
      <Composer
        onSend={send}
        busy={busy}
        blocked={needsRun}
        attached={attached}
        onAttached={setAttached}
        files={files}
        sessionId={attachmentSession}
        onFiles={attachFiles}
        {...(recordProject === null ? {} : { records: <RecordMenu projectId={recordProject} runId={recordRun} onPick={(choice) => void attachChoice(choice)} disabled={needsRun} /> })}
        aside={host === null ? undefined : <ContextRing sessionId={sessionId} agent={agentTitle(host)} context={context} window={window} canCompact={canCompact} />}
      />
      <Modal opened={heldSwitch !== null} onClose={() => { setHeldSwitch(null); }} title={t("context.switch.overTitle")} centered data-testid="switch-over">
        {heldSwitch !== null && (
          <Stack gap="md">
            <Text size="sm">{t("context.switch.over", { carried: format.number(heldSwitch.carried), window: format.number(heldSwitch.window) })}</Text>
            <Group justify="flex-end" gap="xs">
              <Button variant="default" onClick={() => { setHeldSwitch(null); }}>
                {t("context.switch.cancel")}
              </Button>
              {canCompact && sessionId !== null && (
                <Button
                  variant="light"
                  onClick={() => {
                    setHeldSwitch(null);
                    void run(() => sendJson<undefined>(CHAT_PATHS.compact(sessionId), "POST"));
                  }}
                >
                  {t("context.switch.compactFirst")}
                </Button>
              )}
              <Button
                color="orange"
                onClick={() => {
                  const { update } = heldSwitch;
                  setHeldSwitch(null);
                  apply(update);
                }}
              >
                {t("context.switch.anyway")}
              </Button>
            </Group>
          </Stack>
        )}
      </Modal>
    </Stack>
  );
};
