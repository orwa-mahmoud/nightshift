import { HTTP_STATUS } from "@contracts/api";
import type { AgentInfo } from "@contracts/agents";
import type { ChangeSessionRequest, ChatSessionSummary, PendingAsk, SessionPurpose, StartSessionRequest, TranscriptEntry } from "@contracts/chat";
import { ATTACHMENT_KINDS, CHAT_PATHS, RECORD_ATTACHMENTS, SESSION_PURPOSES, SESSION_STATES } from "@contracts/chat";
import { DEFAULT_SHOW_TOOL_CALLS } from "@contracts/settings";
import { NAMESPACES, QUERY_KEYS } from "@core/constants";
import { Alert, Button, Group, Loader, ScrollArea, Stack, Text } from "@mantine/core";
import { Dialog } from "@shared/ui/Dialog";
import { NoAgentWords } from "@shared/agents/SeatFields";
import { type AgentEntry, connectionOf, readyHost, useAgentTitle, useAgents } from "@shared/agents/use-agents";
import { ApiError, sendJson } from "@shared/api/client";
import { reportUnexplained, useFailureText } from "@shared/api/failure";
import { useFormat } from "@shared/format";
import { EffectiveCharacterTag, usePlainView } from "@shared/characters/characters";
import { useIsOffList } from "@shared/projects/use-projects";
import { useAskBefore, useSettings } from "@shared/settings/use-settings";
import { QueryState } from "@shared/ui/QueryState";
import { StateView } from "@shared/ui/StateView";
import { useQueryClient } from "@tanstack/react-query";
import { type ComponentProps, type ReactNode, Suspense, useCallback, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { attachRecord, changeSession, refusedAttachments, rewindSession, sendMessage, setAskBefore, startSession, stopSession, uploadAttachment, useSessions } from "@shared/chat/api";
import { contextOf, shareOf, switchCheck, windowFor } from "@shared/chat/context";
import { ContextRing } from "./ContextRing";
import { ACTION_KINDS, type ApprovalPolicy, NO_ARGUMENTS } from "@contracts/catalog";
import { ApprovalCard } from "@shared/approval/ApprovalCard";
import { useAsksOf } from "@shared/approval/asks";
import { requiredTextArgument, textArgument, wholeNumberArgument } from "@shared/catalog/arguments";
import { useAction } from "@shared/catalog/context";
import { useDraftAttachments } from "./attachments";
import { type RecordChoice, RecordMenu } from "./RecordMenu";
import { QueueLine, useQueueActions } from "./QueueLine";
import { SessionCharacter } from "./SessionCharacter";
import { Thread, type ThreadActions } from "./Thread";
import { type ThreadItem, threadOf } from "./chat-thread";
import type { BlockContext } from "@shared/markdown/Blocks";
import { useLiveSession } from "./use-live-session";
import { withKeys } from "@shared/ui/keys";
import { readKeyOf, useAutoRead } from "./voice/ReadAloud";
import { type Attached, Composer, NOTHING_ATTACHED } from "./Composer";
import { type Chosen, destinationConnection, destinationModel, nextChosen, startingChoice } from "./session-choice";
import { SeatPicker } from "./SeatPicker";
import { AskMode } from "./AskMode";
import { onSession } from "./on-session";
import { useSessionActions } from "./use-session-actions";
import { useShiftChoice } from "./use-shift-choice";
import { ChatHeader } from "./ChatHeader";
import { ChatOptions } from "./ChatOptions";
import classes from "./chat.module.css";
import { AskCard, Entry } from "./ChatEntry";
import type { ChatPlace } from "./chat-place";
import { useAppLinks } from "./use-app-links";
import { useFollowEnd } from "./use-follow-end";
import { IconArrowDown } from "@tabler/icons-react";


interface Props {
  /** The conversation to show; null shows an empty one that starts on the first message. */
  readonly sessionId: string | null;
  readonly place: ChatPlace;
  /** What a new conversation is for, and its project. */
  readonly purpose?: SessionPurpose;
  readonly projectId?: string;
  /** For a shift session: the shift it is for, when the place that opened it knows. */
  readonly shiftId?: string;
  readonly onStarted?: (sessionId: string) => void;
  readonly onMove?: (place: ChatPlace, sessionId: string) => void;
}

/** What makes a transcript entry itself: when it was, what kind, and what it says. */
const entryText = (entry: TranscriptEntry): string => `${entry.at ?? ""} ${entry.kind} ${entry.text}`;

/** The person's own window for a model on one agent's connection, when they set one or the agent lists one. */
const ownWindowOf = (agents: readonly AgentInfo[], host: string | null, connectionId: string | null, modelId: string | null): number | null => {
  const agent = agents.find((candidate) => candidate.host === host);
  const connection = agent === undefined ? undefined : connectionOf(agent, connectionId);
  return connection?.models.find((model) => model.id === modelId)?.contextWindow ?? null;
};

/** Why a new conversation has no agent to run on; null once there is one, or while the agents have not all answered. */
const agentMissing = (host: string | null, sessions: Readonly<{ isPending: boolean; isError: boolean }>, readings: readonly AgentEntry[]): ReactNode => {
  if (host === null) return <NoAgentWords reading={sessions.isPending} unread={sessions.isError} />;
  const answered = readings.flatMap(({ query }) => (query.data === undefined ? [] : [query.data]));
  const haveAnswered = answered.length > 0 && answered.length === readings.length;
  return haveAnswered && !answered.some((agent) => agent.installed && agent.capabilities.chat) ? <NoAgentWords reading={false} unread={false} /> : null;
};

/** What a new conversation starts on, naming only what was chosen for it. */
const startOn = ({ connection, model, effort }: Pick<Chosen, "connection" | "model" | "effort">, askBefore: ApprovalPolicy | null, projectId: string | undefined, shiftId: string | null): Omit<StartSessionRequest, "host" | "purpose"> => ({
  ...(projectId === undefined ? {} : { projectId }),
  ...(shiftId === null ? {} : { shiftId }),
  ...(connection === null ? {} : { connection }),
  ...(model === null ? {} : { model }),
  ...(effort === null ? {} : { effort }),
  ...(askBefore === null ? {} : { askBefore }),
});

/** Something under way, in words beside a turning mark. */
const Waiting = ({ children }: Readonly<{ children: string }>) => (
  <Group gap="xs">
    <Loader size="xs" />
    <Text size="xs" c="dimmed">
      {children}
    </Text>
  </Group>
);

/** The way to the end of a conversation read further up; it stands out while the agent waits for the person. */
const ToEnd = ({ isWaitedFor, onClick }: Readonly<{ isWaitedFor: boolean; onClick: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.chat);
  const { t: tApproval } = useTranslation(NAMESPACES.approval);
  return (
    <Button size="compact-sm" radius="xl" variant={isWaitedFor ? "filled" : "default"} className={classes.toEnd} leftSection={<IconArrowDown size={14} aria-hidden />} onClick={onClick} data-testid="chat-to-end">
      {isWaitedFor ? tApproval("notice.mark") : t("thread.toEnd")}
    </Button>
  );
};

interface TurnsProps {
  readonly session: ChatSessionSummary | null;
  readonly sessionId: string | null;
  /** What its events hold; null for a conversation from before they were kept, which is drawn from its transcript. */
  readonly thread: readonly ThreadItem[] | null;
  readonly transcript: readonly { readonly key: string; readonly item: TranscriptEntry }[];
  readonly showTools: boolean;
  readonly links: BlockContext;
  readonly actions: ThreadActions;
}

/** The turns of a conversation. */
const Turns = ({ session, sessionId, thread, transcript, showTools, links, actions }: Readonly<TurnsProps>) => {
  const host = session?.host ?? "";
  if (thread === null) {
    return transcript.map(({ key, item }) => <Entry key={key} entry={item} host={host} {...(sessionId === null ? {} : { readKey: readKeyOf(sessionId, key) })} />);
  }
  return (
    <Thread
      items={thread}
      sessionId={sessionId}
      host={host}
      connection={session?.connection ?? null}
      showTools={showTools}
      links={links}
      {...actions}
      {...(sessionId === null ? {} : { readKeyOf: (key: string) => readKeyOf(sessionId, key) })}
    />
  );
};

/** A switch held back because what it carries is more than its destination holds. */
interface HeldSwitch {
  readonly update: ChangeSessionRequest;
  readonly carried: number;
  readonly window: number;
}

interface SwitchOverProps {
  readonly held: HeldSwitch | null;
  /** Compacts the conversation first; null where its agent has no way to. */
  readonly onCompact: (() => void) | null;
  readonly onCancel: () => void;
  readonly onGoOn: (update: ChangeSessionRequest) => void;
}

/** Asks what to do with a switch that carries more than its destination holds. */
const SwitchOver = ({ held, onCompact, onCancel, onGoOn }: Readonly<SwitchOverProps>) => {
  const { t } = useTranslation(NAMESPACES.chat);
  const format = useFormat();
  return (
    <Dialog opened={held !== null} onClose={onCancel} title={t("context.switch.overTitle")} centered data-testid="switch-over">
      {held !== null && (
        <Stack gap="md">
          <Text size="sm">{t("context.switch.over", { carried: format.number(held.carried), window: format.number(held.window) })}</Text>
          <Group justify="flex-end" gap="xs">
            <Button variant="default" onClick={onCancel}>
              {t("context.switch.cancel")}
            </Button>
            {onCompact !== null && (
              <Button variant="light" onClick={onCompact}>
                {t("context.switch.compactFirst")}
              </Button>
            )}
            <Button color="orange" onClick={() => { onGoOn(held.update); }}>
              {t("context.switch.anyway")}
            </Button>
          </Group>
        </Stack>
      )}
    </Dialog>
  );
};

interface ChatTopProps {
  readonly header: Omit<ComponentProps<typeof ChatHeader>, "options">;
  readonly isOffList: boolean;
  readonly onSeat: (update: ChangeSessionRequest) => void;
  readonly onProblem: (cause: unknown) => void;
}

/** What stands over a conversation: its header, who its agent acts as, and a word when its project is on no list. */
const ChatTop = ({ header, isOffList, onSeat, onProblem }: ChatTopProps) => {
  const { t } = useTranslation(NAMESPACES.chat);
  const plain = usePlainView();
  const { session } = header;
  return (
    <div className={classes.column}>
      <ChatHeader {...header} options={session !== null && <ChatOptions><SessionCharacter session={session} onSeat={onSeat} onProblem={onProblem} /></ChatOptions>} />
      {session?.character.character != null && !plain && <EffectiveCharacterTag effective={session.character} />}
      {isOffList && <Text size="sm" c="dimmed" role="note" data-testid="chat-off-list">{t("offList")}</Text>}
    </div>
  );
};

interface ChatBodyProps {
  readonly turns: TurnsProps;
  /** What stands in the thread's place until the conversation is read; null once it is. */
  readonly reading: ReactNode;
  /** What an agent asks the person: about its own tools, and before it changes a record. */
  readonly pending: readonly PendingAsk[];
  readonly asks: ReturnType<typeof useAsksOf>;
  /** Whether the agent works and nothing of its reply shows yet. */
  readonly isSilent: boolean;
  /** What an empty conversation says; null once something stands in it. */
  readonly empty: string | null;
  readonly follow: ReturnType<typeof useFollowEnd>;
}

/** The part of a conversation that scrolls: its turns, and under them what its agent waits on. */
const ChatBody = ({ turns, reading, pending, asks, isSilent, empty, follow }: ChatBodyProps) => {
  const { t } = useTranslation(NAMESPACES.chat);
  const agentTitle = useAgentTitle();
  const { session, sessionId } = turns;
  const waits = pending.length + asks.length;
  const agent = agentTitle(session?.host ?? "");
  return (
    <div className={classes.scroll}>
      <ScrollArea h="100%" type="auto" offsetScrollbars="present" viewportRef={follow.viewport} onScrollPositionChange={follow.onScroll}>
        <Stack gap="md" className={classes.column} py="xs" ref={follow.content}>
          {reading}
          {reading === null && empty !== null && (
            <Text size="sm" c="dimmed">
              {empty}
            </Text>
          )}
          <Turns {...turns} />
          {sessionId !== null && pending.map((ask) => <AskCard key={ask.requestId} sessionId={sessionId} ask={ask} agent={agent} />)}
          {/* A card loads the words of what it is about, and the rest of the conversation stays in place meanwhile. */}
          <Suspense fallback={null}>
            {asks.map((ask) => <ApprovalCard key={ask.callId} ask={ask} agent={agent} />)}
          </Suspense>
          {isSilent && waits === 0 && <Waiting>{t("working")}</Waiting>}
        </Stack>
      </ScrollArea>
      {follow.away && <ToEnd isWaitedFor={waits > 0} onClick={follow.toEnd} />}
    </div>
  );
};

/** One conversation: its turns, the reply being written, what the agent waits on, and the composer. */
export const ChatView = ({ sessionId, place, purpose = SESSION_PURPOSES.assistant, projectId, shiftId, onStarted, onMove }: Readonly<Props>) => {
  const { t } = useTranslation(NAMESPACES.chat);
  const { t: tCommon } = useTranslation();
  const failure = useFailureText();
  const queryClient = useQueryClient();
  const sessions = useSessions();
  const { detail, events, partial, thinking } = useLiveSession(sessionId);
  const settings = useSettings();
  const showTools = settings.data?.settings.showToolCalls ?? DEFAULT_SHOW_TOOL_CALLS;
  const thread = useMemo(() => threadOf(events, partial, thinking), [events, partial, thinking]);
  /** What is still arriving. */
  const streaming = partial + thinking;
  const [picked, setPicked] = useState<Chosen | null>(null);
  /** When a conversation not started yet asks, once the person chose otherwise than their setting. */
  const [pickedMode, setPickedMode] = useState<ApprovalPolicy | null>(null);
  const byDefault = useAskBefore();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  /** What the message being written answers and quotes. */
  const [attached, setAttached] = useState<Attached>(NOTHING_ATTACHED);
  const writing = useRef<HTMLTextAreaElement>(null);
  const { forShift, field: shiftField, missing: shiftMissing } = useShiftChoice({ sessionId, purpose, projectId, shiftId });
  const follow = useFollowEnd(sessionId);
  const session = detail.data?.session ?? null;
  const { entries: readings, agents } = useAgents();
  /** What a conversation not started yet will start on. */
  const chosen = useMemo(() => picked ?? startingChoice(sessions.data?.sessions ?? [], agents), [picked, sessions.data, agents]);
  /** The conversation started here before its first message or attachment, until the place that shows it opens it by its id. */
  const [startedId, setStartedId] = useState<string | null>(null);
  const startsHere = sessionId === null || sessionId === startedId;
  /** The agent it runs on: its own once it is read, or the one a conversation begun here starts on. */
  const host = session?.host ?? (startsHere ? (chosen.host ?? readyHost(sessions.data?.hosts ?? [], agents)) : null);
  const agentTitle = useAgentTitle();
  // The room the conversation takes, from what its host reported, against the window that applies.
  const context = useMemo(() => contextOf(events), [events]);
  const ownWindow = (agentHost: string | null, connectionId: string | null, modelId: string | null): number | null => ownWindowOf(agents, agentHost, connectionId, modelId);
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
        arguments: NO_ARGUMENTS,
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
        arguments: NO_ARGUMENTS,
        ...onSession(sessionId),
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
  const [heldSwitch, setHeldSwitch] = useState<HeldSwitch | null>(null);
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
  /** The changes to the records its agent waits for the person to answer. */
  const asks = useAsksOf(sessionId);
  const waits = pending.length + asks.length;
  const queue = detail.data?.queue ?? null;
  useQueueActions(sessionId, queue);
  const working = session?.state === SESSION_STATES.working || session?.state === SESSION_STATES.starting;

  useAutoRead(sessionId, entries, detail.data !== undefined);

  const links = useAppLinks(place, sessionId);
  /** Runs one request, shows its failure in place, and says whether it went through. */
  const run = async (work: () => Promise<unknown>): Promise<boolean> => {
    setError(null);
    setBusy(true);
    try {
      await work();
      return true;
    } catch (cause) {
      reportUnexplained(cause, "chat");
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
        if (host === null) throw new Error("no agent on this computer can hold a conversation yet");
        const started = await startSession({
          host,
          purpose,
          ...startOn(chosen, pickedMode, projectId, purpose === SESSION_PURPOSES.shift ? forShift : null),
        });
        void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.chatSessions });
        setStartedId(started.id);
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
  }, [sessionId, host, purpose, projectId, forShift, chosen, pickedMode, queryClient, onStarted]);
  const files = useDraftAttachments(ensureSession, failure);
  /** The conversation the attachments are kept in: the one open, or the one started here for them. */
  const attachmentSession = sessionId ?? startedId;
  const attachFiles = (picked: readonly File[]) => {
    for (const file of picked) {
      void files.attach({ name: file.name, bytes: file.size, kind: ATTACHMENT_KINDS.upload, record: null, mediaType: file.type }, (id) => uploadAttachment(id, file));
    }
  };
  const attachChoice = (choice: Pick<RecordChoice, "label" | "request">) =>
    files.attach({ name: choice.label, bytes: 0, kind: ATTACHMENT_KINDS.record, record: choice.request.record, mediaType: "" }, (id) => attachRecord(id, { ...choice.request, name: choice.label }));
  const isOffList = useIsOffList(session?.projectId ?? null);
  // Records belong to a project on the list: the assistant's conversations have none to attach.
  const recordProject = isOffList ? null : (session?.projectId ?? projectId ?? null);
  const recordShift = session?.shiftId ?? shiftId ?? null;
  useAction(
    () => ({
      descriptor: {
        key: "chat.attachRecord",
        kind: ACTION_KINDS.write,
        description:
          "Attach one of the project's records to the message being written in the open conversation: a receipt, a decision, a plan, a shift's evidence or a shift's shift log. The record stays where it is and goes to the agent by its path when the person sends the message. Name it by its path inside the project, as the shift, decision and plan screens name it.",
        arguments: {
          type: "object",
          properties: {
            record: { type: "string", enum: Object.values(RECORD_ATTACHMENTS), description: "Which kind of record it is." },
            path: { type: "string", description: "The record's path inside the project." },
          },
          required: ["record", "path"],
          additionalProperties: false,
        },
        ...onSession(sessionId),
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

  const send = (text: string, attachments: readonly string[]) => {
    follow.toEnd();
    return run(async () => {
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
  };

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
  // A shift has one agent: its conversation is never rewound into a second one.
  const rewinds = sessionId !== null && (session?.purpose ?? purpose) !== SESSION_PURPOSES.shift;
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
        ...onSession(sessionId),
      },
      isAvailable: () => rewinds,
      run: async (args) => {
        if (sessionId === null) throw new Error("no conversation is open");
        const carried = await rewindSession(sessionId, { seq: wholeNumberArgument(args, "seq"), text: requiredTextArgument(args, "text") });
        void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.chatSessions });
        onStarted?.(carried.session.id);
        return carried;
      },
    }),
    [sessionId, rewinds],
  );

  /** Holds a move for the person to decide when the conversation is more than its destination's window; false when it can go ahead. */
  const holdsBack = (update: ChangeSessionRequest): boolean => {
    // Before a switch, only what is carried to the destination is weighed against its window.
    const moves = update.host !== undefined || update.connection !== undefined;
    if (!moves && update.model === undefined) return false;
    const toModel = destinationModel(update, moves, session);
    const check = switchCheck({ purpose: session?.purpose ?? purpose, change: update, used: context.used, destinationWindow: windowFor(ownWindow(update.host ?? host, destinationConnection(update, session), toModel), null, toModel) });
    if (check.kind === "over") {
      setHeldSwitch({ update, carried: check.carried, window: check.window });
      return true;
    }
    setStartsFresh(check.kind === "fresh");
    return false;
  };

  const change = (update: ChangeSessionRequest) => {
    if (sessionId === null) setPicked(nextChosen(chosen, update));
    else if (!holdsBack(update)) apply(update);
  };

  useSessionActions(session, working, async (update) => {
    if (sessionId === null) throw new Error("no conversation is open");
    if (holdsBack(update)) return false;
    await changeSession(sessionId, update);
    void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.chatSession(sessionId) });
    return true;
  });

  const changeMode = (mode: ApprovalPolicy) => {
    if (sessionId === null) {
      setPickedMode(mode);
      return;
    }
    void run(() => setAskBefore(sessionId, mode)).then(() => queryClient.invalidateQueries({ queryKey: QUERY_KEYS.chatSession(sessionId) }));
  };

  /** Moves the conversation as asked. */
  const apply = (update: ChangeSessionRequest) => {
    if (sessionId === null) return;
    void run(() => changeSession(sessionId, update)).then((changed) => {
      if (changed) void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.chatSession(sessionId) });
    });
  };

  /** The conversation's link leads to none the app keeps. */
  const isGone = detail.data === undefined && detail.error instanceof ApiError && detail.error.status === HTTP_STATUS.notFound;
  /** What stands in the thread's place until the conversation is read; null once it is, and for one not started yet. */
  const unread = (): ReactNode => {
    if (sessionId === null || detail.data !== undefined) return null;
    if (isGone) return <StateView state={{ kind: "empty", message: t("gone") }} />;
    return (
      <QueryState isPending={detail.isPending} error={detail.error} hasData={false} onRetry={() => void detail.refetch()} skeleton={<Waiting>{tCommon("states.loading")}</Waiting>}>
        {null}
      </QueryState>
    );
  };
  const reading = unread();
  const isEmpty = entries.length === 0 && thread.length === 0 && streaming === "";
  const blocked = (sessionId === null ? agentMissing(host, sessions, readings) : null) ?? shiftMissing;
  /** Attaches a message to the one being written, and leaves the person where they write it. */
  const answerWith = (attach: (current: Attached) => Attached): void => {
    setAttached(attach);
    writing.current?.focus();
  };
  /** What the person can do with one turn. */
  const turnActions: ThreadActions = {
    onQuote: (text) => { answerWith((current) => ({ ...current, quotes: [...current.quotes, text] })); },
    onReply: (reply) => { answerWith((current) => ({ ...current, reply })); },
    ...(rewinds ? { onEdit: rewind } : {}),
    ...(onStarted === undefined ? {} : { onOpenSession: onStarted }),
  };
  const compactFirst = (id: string) => () => {
    setHeldSwitch(null);
    void run(() => sendJson<undefined>(CHAT_PATHS.compact(id), "POST"));
  };

  return (
    <Stack gap="xs" h="100%" style={{ minHeight: 0 }} data-testid="chat-view">
      {/* In the panel, whose header already names the assistant, a conversation shows its heading once it has its own title. */}
      {(place !== "panel" || session !== null) && !isGone && (
        <ChatTop header={{ session, sessionId, place, purpose, working, waits: waits > 0, onMove }} isOffList={isOffList} onSeat={change} onProblem={(cause) => { setError(failure(cause)); }} />
      )}
      <ChatBody
        turns={{ session, sessionId, thread: fromEvents ? thread : null, transcript: legacy, showTools, links, actions: turnActions }}
        reading={reading}
        pending={pending}
        asks={asks}
        isSilent={working && streaming === ""}
        empty={isEmpty ? t(`empty.${session?.purpose ?? purpose}`) : null}
        follow={follow}
      />
      <Stack gap="xs" className={classes.column}>
        {shiftField}
        {error !== null && <StateView state={{ kind: "failed", message: error }} />}
        {sessionId !== null && queue !== null && <QueueLine key={sessionId} sessionId={sessionId} queue={queue} events={events} />}
        {startsFresh && (
          <Alert color="blue" variant="light" withCloseButton onClose={() => { setStartsFresh(false); }} role="status" data-testid="switch-fresh">
            {t("context.switch.fresh")}
          </Alert>
        )}
        {!isGone && (
          <Composer
            conversation={sessionId ?? ["new", purpose, projectId, shiftId].join(":")}
            field={writing}
            onSend={send}
            busy={busy}
            blocked={blocked}
            attached={attached}
            onAttached={setAttached}
            files={files}
            sessionId={attachmentSession}
            onFiles={attachFiles}
            {...(recordProject === null ? {} : { records: <RecordMenu projectId={recordProject} shiftId={recordShift} onPick={(choice) => void attachChoice(choice)} disabled={blocked !== null} /> })}
            {...(host === null ? {} : { seat: <SeatPicker seat={{ host, connection: seat.connection, model: seat.model, effort: seat.effort }} projectId={session?.projectId ?? projectId ?? null} onChange={change} /> })}
            mode={<AskMode sessionId={sessionId} mode={session?.askBefore ?? pickedMode ?? byDefault} agent={host === null ? t("assistant") : agentTitle(host)} onChange={changeMode} />}
            {...(working && sessionId !== null ? { onStop: () => void run(() => stopSession(sessionId)) } : {})}
            aside={host === null ? undefined : <ContextRing sessionId={sessionId} agent={agentTitle(host)} context={context} window={window} canCompact={canCompact} />}
          />
        )}
      </Stack>
      <SwitchOver
        held={heldSwitch}
        onCompact={canCompact && sessionId !== null ? compactFirst(sessionId) : null}
        onCancel={() => { setHeldSwitch(null); }}
        onGoOn={(update) => {
          setHeldSwitch(null);
          apply(update);
        }}
      />
    </Stack>
  );
};
