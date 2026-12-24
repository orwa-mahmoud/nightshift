import type { AgentInfo } from "@contracts/agents";
import type { ChangeSessionRequest, SessionPurpose, TranscriptEntry } from "@contracts/chat";
import { CHAT_PATHS, SESSION_PURPOSES } from "@contracts/chat";
import { DEFAULT_SHOW_TOOL_CALLS } from "@contracts/settings";
import { NAMESPACES, QUERY_KEYS } from "@core/constants";
import { Alert, Stack, Text } from "@mantine/core";
import { NoAgentWords } from "@shared/agents/SeatFields";
import { type AgentEntry, connectionOf, readyHost, useAgents } from "@shared/agents/use-agents";
import { sendJson } from "@shared/api/client";
import { reportUnexplained, useFailureText } from "@shared/api/failure";
import { EffectiveCharacterTag, usePlainView } from "@shared/characters/characters";
import { useIsOffList } from "@shared/projects/use-projects";
import { useAskBefore, useSettings } from "@shared/settings/use-settings";
import { StateView } from "@shared/ui/StateView";
import { useQueryClient } from "@tanstack/react-query";
import { type ComponentProps, type ReactNode, useCallback, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { changeSession, refusedAttachments, sendMessage, setAskBefore, stopSession, useSessions } from "@shared/chat/api";
import { contextOf, switchCheck, windowFor } from "@shared/chat/context";
import { type ApprovalPolicy } from "@contracts/catalog";
import { useAsksOf } from "@shared/approval/asks";
import { QueueLine } from "./QueueLine";
import { useQueueActions } from "./use-queue-actions";
import { SessionCharacter } from "./SessionCharacter";
import { type ThreadActions } from "./Thread";
import { threadOf } from "./chat-thread";
import { useLiveSession } from "./use-live-session";
import { withKeys } from "@shared/ui/keys";
import { useAutoRead } from "./voice/ReadAloud";
import { type Attached, NOTHING_ATTACHED } from "./Composer";
import { type Chosen, destinationConnection, destinationModel, nextChosen, seatOnceAsked, startingChoice } from "./session-choice";
import { SeatedComposer } from "./SeatedComposer";
import { isAnswering } from "./session-state";
import { canRewind, useRewind } from "./use-rewind";
import { useSessionActions } from "./use-session-actions";
import { useShiftChoice } from "./use-shift-choice";
import { ChatHeader } from "./ChatHeader";
import { ChatOptions } from "./ChatOptions";
import type { ChatPlace } from "./chat-place";
import { useAppLinks } from "./use-app-links";
import { useFollowEnd } from "./use-follow-end";
import { ChatBody, isKeptNoMore, leadsNowhere } from "./ChatBody";
import { type HeldSwitch, SwitchOver } from "./SwitchOver";
import { useContextActions } from "./use-context-actions";
import { useMessageAttachments } from "./use-message-attachments";
import { type StartOn, useStartedSession } from "./use-started-session";
import classes from "./chat.module.css";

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

/** The seat the message box shows: the agent with what it runs on; null while there is no agent. */
const seatOn = (host: string | null, { connection, model, effort }: Pick<Chosen, "connection" | "model" | "effort">) => (host === null ? null : { host, connection, model, effort });

/** What a new conversation starts on, naming only what was chosen for it. */
const startOn = ({ host, connection, model, effort }: Chosen, askBefore: ApprovalPolicy | null, projectId: string | undefined, shiftId: string | null): StartOn => {
  if (host === null) throw new Error("no agent on this computer can hold a conversation yet");
  return {
    host,
    ...(projectId === undefined ? {} : { projectId }),
    ...(shiftId === null ? {} : { shiftId }),
    ...(connection === null ? {} : { connection }),
    ...(model === null ? {} : { model }),
    ...(effort === null ? {} : { effort }),
    ...(askBefore === null ? {} : { askBefore }),
  };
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

/** One conversation: its turns, the reply being written, what the agent waits on, and the composer. */
export const ChatView = ({ sessionId, place, purpose = SESSION_PURPOSES.assistant, projectId, shiftId, onStarted, onMove }: Readonly<Props>) => {
  const { t } = useTranslation(NAMESPACES.chat);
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
  const { overview, entries: readings, agents } = useAgents();
  /** What a conversation not started yet will start on. */
  const chosen = useMemo(() => picked ?? startingChoice(sessions.data?.sessions ?? [], agents), [picked, sessions.data, agents]);
  const { startedId, openOrStart } = useStartedSession(sessionId, purpose, onStarted);
  const startsHere = sessionId === null || sessionId === startedId;
  /** The agent it runs on: its own once it is read, or the one a conversation begun here starts on. */
  const host = session?.host ?? (startsHere ? (chosen.host ?? readyHost(sessions.data?.hosts ?? [], agents)) : null);
  /** Nothing was picked and some agent has not answered yet, so what the conversation starts on is not known. */
  const isAsking = picked === null && chosen.host === null && (overview.isPending || readings.some(({ query }) => query.isPending));
  // The room the conversation takes, from what its host reported, against the window that applies.
  const context = useMemo(() => contextOf(events), [events]);
  const ownWindow = (agentHost: string | null, connectionId: string | null, modelId: string | null): number | null => ownWindowOf(agents, agentHost, connectionId, modelId);
  /** Where the conversation sits: on what it was started on, or on what the person chose for it before it starts. */
  const seat = session ?? chosen;
  const modelInUse = seat.model ?? context.model;
  const window = windowFor(ownWindow(host, seat.connection, modelInUse), context.hostWindow, modelInUse);
  const canCompact = agents.find((agent) => agent.host === host)?.capabilities.chatCompact ?? false;
  useContextActions({ sessionId, context, window, model: modelInUse, canCompact });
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
  const working = isAnswering(session);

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

  const ensureSession = useCallback(
    () =>
      openOrStart(async () => {
        const on = isAsking ? await seatOnceAsked(queryClient, sessions.data) : { ...chosen, host };
        return startOn(on, pickedMode, projectId, purpose === SESSION_PURPOSES.shift ? forShift : null);
      }),
    [openOrStart, host, chosen, isAsking, sessions.data, pickedMode, projectId, purpose, forShift, queryClient],
  );
  /** The conversation the attachments are kept in: the one open, or the one started here for them. */
  const attachmentSession = sessionId ?? startedId;
  const isOffList = useIsOffList(session?.projectId ?? null);
  // Records belong to a project on the list: the assistant's conversations have none to attach.
  const recordProject = isOffList ? null : (session?.projectId ?? projectId ?? null);
  const { files, attachFiles, attachChoice } = useMessageAttachments({ sessionId, ensureSession, takesRecords: recordProject !== null });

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

  const carryOn = useRewind(sessionId, session?.purpose ?? purpose, onStarted);
  const rewind = (seq: number, text: string) =>
    run(async () => {
      await carryOn(seq, text);
      setAttached(NOTHING_ATTACHED);
    });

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

  const isGone = leadsNowhere(detail);
  const whyBlocked = (): ReactNode => {
    if (sessionId === null) return agentMissing(host, sessions, readings) ?? shiftMissing;
    // What was read and typed stays on screen, to copy, though nothing can be sent to it.
    return isKeptNoMore(detail) ? t("gone") : shiftMissing;
  };
  const blocked = whyBlocked();
  /** Attaches a message to the one being written, and leaves the person where they write it. */
  const answerWith = (attach: (current: Attached) => Attached): void => {
    setAttached(attach);
    writing.current?.focus();
  };
  /** What the person can do with one turn. */
  const turnActions: ThreadActions = {
    onQuote: (text) => { answerWith((current) => ({ ...current, quotes: [...current.quotes, text] })); },
    onReply: (reply) => { answerWith((current) => ({ ...current, reply })); },
    ...(canRewind(sessionId, session?.purpose ?? purpose) ? { onEdit: rewind } : {}),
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
        detail={detail}
        purpose={session?.purpose ?? purpose}
        pending={pending}
        asks={asks}
        isSilent={working && streaming === ""}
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
          <SeatedComposer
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
            {...(working && sessionId !== null ? { onStop: () => void run(() => stopSession(sessionId)) } : {})}
            openId={sessionId}
            seat={seatOn(host, seat)}
            onSeat={change}
            projectId={session?.projectId ?? projectId ?? null}
            recordsOf={recordProject === null ? null : { projectId: recordProject, shiftId: session?.shiftId ?? shiftId ?? null }}
            onRecord={(choice) => void attachChoice(choice)}
            askBefore={session?.askBefore ?? pickedMode ?? byDefault}
            onAskBefore={changeMode}
            room={{ context, window, canCompact }}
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
