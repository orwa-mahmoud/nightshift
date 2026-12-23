import { ERROR_CODES } from "@contracts/api";
import type { ArgumentField } from "@contracts/catalog";
import { ACTION_KINDS, NO_ARGUMENTS } from "@contracts/catalog";
import type { KeptEvent, MessageQueue, QueueChange, QueuedMessage, QueueResponse, SessionDetail } from "@contracts/chat";
import { CHAT_PATHS, QUEUE_MODES, QUEUED_STATES, SEND_NOW_RESULTS } from "@contracts/chat";
import { NAMESPACES, QUERY_KEYS } from "@core/constants";
import { leftToRight } from "@core/direction";
import { ActionIcon, Alert, Button, Group, Paper, SegmentedControl, Stack, Text, Textarea, Tooltip } from "@mantine/core";
import { errorCodeOf, getJson, sendJson } from "@shared/api/client";
import { useFailureText } from "@shared/api/failure";
import type { ActionDefinition } from "@shared/catalog/catalog";
import { enumOf, requiredTextArgument, textArgument, wholeNumberArgument } from "@shared/catalog/arguments";
import { useAction } from "@shared/catalog/context";
import { sendMessage } from "@shared/chat/api";
import { useReturnFocus } from "@shared/hooks/use-return-focus";
import { writeOn } from "@shared/ui/write-on";
import { IconArrowDown, IconArrowUp, IconPencil, IconSend, IconTrash } from "@tabler/icons-react";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { type ReactNode, type Ref, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { AttachmentChip, useAttachmentStatus } from "./attachments";
import { onSession } from "./on-session";
import { useWaitingEdits, type WaitingEdit, wentOut } from "./waiting-edits";

const ICON = 14;

/** How a line sends its messages: all together when that is asked for, else one a turn. */
const modeOf = (value: unknown): MessageQueue["mode"] => (value === QUEUE_MODES.together ? QUEUE_MODES.together : QUEUE_MODES.each);

const changeQueue = (sessionId: string, change: QueueChange) => sendJson<QueueResponse>(CHAT_PATHS.queue(sessionId), "POST", change);

/** Sends one change to a session's line, and has every screen read the line again. A change made from an older view is refused. */
const useQueueChange = (sessionId: string) => {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (change: QueueChange) => changeQueue(sessionId, change),
    onSettled: () => queryClient.invalidateQueries({ queryKey: QUERY_KEYS.chatSession(sessionId) }),
  });
};

/** Puts the message with this text, just added to the end of a session's line, at its front. */
const moveToFront = async (sessionId: string, text: string): Promise<void> => {
  const { queue } = await getJson<SessionDetail>(CHAT_PATHS.session(sessionId));
  const added = queue.messages.findLast((message) => message.text === text);
  if (added !== undefined && added.id !== queue.messages[0]?.id) await changeQueue(sessionId, { op: "move", id: added.id, to: 0, revision: queue.revision });
};

/** Sends words as a session's next message: at once while its agent is free, else at the front of its line. `onTaken` follows as soon as the words are in the conversation or its line. */
const useSendNext = (sessionId: string) => {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async ({ words, onTaken }: Readonly<{ words: string; onTaken: () => void }>) => {
      const { queued } = await sendMessage(sessionId, words);
      onTaken();
      if (queued) await moveToFront(sessionId, words);
    },
    onSettled: () => queryClient.invalidateQueries({ queryKey: QUERY_KEYS.chatSession(sessionId) }),
  });
};

/** Lets an agent work a session's line through the catalog, as the screen does. */
export const useQueueActions = (sessionId: string | null, queue: MessageQueue | null): void => {
  const queryClient = useQueryClient();
  const ids = (queue?.messages ?? []).map((message) => message.id);
  const revision = queue?.revision ?? 0;
  const idOf: ArgumentField = { type: "string", enum: enumOf(ids), description: "The waiting message." };
  const run = async (change: QueueChange) => {
    if (sessionId === null) throw new Error("no conversation is open");
    const result = await changeQueue(sessionId, change);
    void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.chatSession(sessionId) });
    return result;
  };
  const define = (key: string, description: string, properties: Readonly<Record<string, ArgumentField>>, required: readonly string[], change: (args: Readonly<Record<string, unknown>>) => QueueChange, needsMessage: boolean): ActionDefinition => ({
    descriptor: { key, kind: ACTION_KINDS.write, description, arguments: { type: "object", properties, required, additionalProperties: false }, ...onSession(sessionId) },
    isAvailable: () => sessionId !== null && (!needsMessage || ids.length > 0),
    run: (args: Readonly<Record<string, unknown>>) => run(change(args)),
  });
  const deps = [sessionId, ids.join("|"), revision];
  useAction(
    () => ({
      descriptor: { key: "chat.queue.list", kind: ACTION_KINDS.read, description: "List the messages waiting in the open conversation's line, in the order they will be sent.", arguments: NO_ARGUMENTS, ...onSession(sessionId) },
      isAvailable: () => sessionId !== null,
      run: () => queue ?? { revision: 0, mode: QUEUE_MODES.each, messages: [] },
    }),
    deps,
  );
  useAction(() => define("chat.queue.add", "Add a message to the end of the open conversation's line; it is sent when its turn comes.", { text: { type: "string", description: "The message." } }, ["text"], (args) => ({ op: "add", text: requiredTextArgument(args, "text") }), false), deps);
  useAction(() => define("chat.queue.edit", "Change the text of a waiting message.", { id: idOf, text: { type: "string", description: "The new text." } }, ["id", "text"], (args) => ({ op: "edit", id: requiredTextArgument(args, "id"), text: textArgument(args.text), revision }), true), deps);
  useAction(() => define("chat.queue.remove", "Take a waiting message out of the line without sending it.", { id: idOf }, ["id"], (args) => ({ op: "remove", id: requiredTextArgument(args, "id"), revision }), true), deps);
  useAction(() => define("chat.queue.reorder", "Move a waiting message to another place in the line.", { id: idOf, to: { type: "number", minimum: 0, description: "Its new place, counted from 0." } }, ["id", "to"], (args) => ({ op: "move", id: requiredTextArgument(args, "id"), to: wholeNumberArgument(args, "to"), revision }), true), deps);
  useAction(() => define("chat.queue.sendNow", "Send a waiting message now: into the running turn where the agent can take it, otherwise next.", { id: idOf }, ["id"], (args) => ({ op: "send-now", id: requiredTextArgument(args, "id"), revision }), true), deps);
  useAction(() => define("chat.queue.mode", "Choose how the waiting messages go: one at the end of each turn, or all of them together as one turn.", { mode: { type: "string", enum: Object.values(QUEUE_MODES), description: "How they go." } }, ["mode"], (args) => ({ op: "mode", mode: modeOf(args.mode), revision }), true), deps);
  useAction(() => define("chat.queue.clear", "Remove every waiting message from the line without sending any.", {}, [], () => ({ op: "clear", revision }), true), deps);
};

/** Asks for one change to the line; what follows runs only once it went through. */
type Change = (next: QueueChange, after?: { readonly onSuccess: () => void }) => void;

/** What a waiting message carries, each with how it goes now or why it cannot. */
const Carried = ({ message, sessionId }: Readonly<{ message: QueuedMessage; sessionId: string }>) => {
  const status = useAttachmentStatus();
  if (message.attachments.length === 0) return null;
  return (
    <Group gap={6} data-testid="queued-attachments">
      {message.attachments.map((attachment) => (
        <AttachmentChip
          key={attachment.id}
          attachment={attachment}
          sessionId={sessionId}
          status={status.of(attachment)}
          problem={attachment.refusal !== null || !attachment.present}
        />
      ))}
    </Group>
  );
};

/**
 * A message held because a file it carries could not go when its turn came: it names each such
 * file, whose own reason shows on it, and offers to take one off or to try once more once the file
 * is back. Nothing of it was sent.
 */
const Held = ({ message, revision, change, busy }: Readonly<{ message: QueuedMessage; revision: number; change: Change; busy: boolean }>) => {
  const { t } = useTranslation(NAMESPACES.chat);
  const missing = message.attachments.filter((attachment) => attachment.refusal !== null);
  return (
    <Alert color="orange" variant="light" p="xs" data-testid="queued-held">
      <Stack gap={4}>
        <Text size="xs">{t("queue.held", { names: missing.map((attachment) => leftToRight(attachment.name)).join(", ") })}</Text>
        <Group gap="xs">
          {missing.map((attachment) => (
            <Button
              key={attachment.id}
              size="compact-xs"
              variant="default"
              disabled={busy}
              onClick={() => {
                change({ op: "edit", id: message.id, text: message.text, attachments: message.attachments.filter((kept) => kept.id !== attachment.id).map((kept) => kept.id), revision });
              }}
            >
              {t("queue.takeOff", { name: leftToRight(attachment.name) })}
            </Button>
          ))}
          <Button size="compact-xs" variant="default" disabled={busy} onClick={() => { change({ op: "settle", id: message.id, again: true, revision }); }}>
            {t("queue.tryAgain")}
          </Button>
        </Group>
      </Stack>
    </Alert>
  );
};

/** A waiting message's words, with what can be done with it. */
const Words = ({ message, index, last, revision, change, busy, onEdit, editButton }: Readonly<{ message: QueuedMessage; index: number; last: boolean; revision: number; change: Change; busy: boolean; onEdit: () => void; editButton: Ref<HTMLButtonElement> }>) => {
  const { t } = useTranslation(NAMESPACES.chat);
  const held = message.state === QUEUED_STATES.held;
  const going = message.state === QUEUED_STATES.sending;
  const act = (label: string, icon: ReactNode, onClick: () => void, disabled = false, ref?: Ref<HTMLButtonElement>) => (
    <Tooltip label={label}>
      <ActionIcon ref={ref} size="sm" variant="subtle" color="gray" aria-label={label} onClick={onClick} disabled={busy || going || disabled}>
        {icon}
      </ActionIcon>
    </Tooltip>
  );
  return (
    <Group gap={4} wrap="nowrap" align="flex-start">
      <Text size="sm" dir="auto" style={{ flex: 1, minWidth: 0, whiteSpace: "pre-wrap", overflowWrap: "anywhere" }}>
        {message.text}
      </Text>
      {message.state !== QUEUED_STATES.uncertain && (
        <Group gap={0} wrap="nowrap" style={{ flex: "none" }}>
          {act(t("queue.edit"), <IconPencil size={ICON} />, onEdit, false, editButton)}
          {!held && act(t("queue.up"), <IconArrowUp size={ICON} />, () => { change({ op: "move", id: message.id, to: index - 1, revision }); }, index === 0)}
          {!held && act(t("queue.down"), <IconArrowDown size={ICON} />, () => { change({ op: "move", id: message.id, to: index + 1, revision }); }, last)}
          {!held && act(t("queue.sendNow"), <IconSend size={ICON} />, () => { change({ op: "send-now", id: message.id, revision }); })}
          {act(t("queue.remove"), <IconTrash size={ICON} />, () => { change({ op: "remove", id: message.id, revision }); })}
        </Group>
      )}
    </Group>
  );
};

/** How a waiting message stands: what it carries, and why it waits longer than its turn. */
const Standing = ({ sessionId, message, revision, change, busy }: Readonly<{ sessionId: string; message: QueuedMessage; revision: number; change: Change; busy: boolean }>) => {
  const { t } = useTranslation(NAMESPACES.chat);
  return (
    <>
      <Carried message={message} sessionId={sessionId} />
      {message.state === QUEUED_STATES.held && <Held message={message} revision={revision} change={change} busy={busy} />}
      {message.state === QUEUED_STATES.sending && (
        <Text size="xs" c="dimmed">
          {t("queue.going")}
        </Text>
      )}
      {message.state === QUEUED_STATES.uncertain && (
        <Alert color="yellow" variant="light" p="xs" data-testid="queued-uncertain">
          <Stack gap={4}>
            <Text size="xs">{t("queue.uncertain")}</Text>
            <Group gap="xs">
              <Button size="compact-xs" variant="default" disabled={busy} onClick={() => { change({ op: "settle", id: message.id, again: true, revision }); }}>
                {t("queue.sendAgain")}
              </Button>
              <Button size="compact-xs" variant="default" disabled={busy} onClick={() => { change({ op: "settle", id: message.id, again: false, revision }); }}>
                {t("queue.arrived")}
              </Button>
            </Group>
          </Stack>
        </Alert>
      )}
    </>
  );
};

/** An open edit, and what the person does with it. */
interface Editing {
  readonly edit: WaitingEdit;
  /** The conversation holds the message as it was before the edit. */
  readonly sent: boolean;
  readonly onWords: (words: string) => void;
  /** The waiting message takes the words. */
  readonly onSave: () => void;
  /** The words go as the conversation's next message, once the one they were written for has left the line. */
  readonly onSendNext: () => void;
  readonly onClose: () => void;
}

/** An open edit. Without a message, the one it was opened on has left the line: the form says so, and its words are sent as the next message or dropped. */
const EditForm = ({ message, editing, focused, busy }: Readonly<{ message: QueuedMessage | undefined; editing: Editing; focused: boolean; busy: boolean }>) => {
  const { t } = useTranslation(NAMESPACES.chat);
  const { words } = editing.edit;
  const empty = words.trim() === "";
  return (
    <Stack gap={4}>
      {message === undefined && (
        <Text size="xs" role="status" data-testid="queued-left">
          {t(editing.sent ? "queue.wentOut" : "queue.left")}
        </Text>
      )}
      <Textarea dir="auto" ref={focused ? writeOn : null} aria-label={t(message === undefined ? "queue.kept" : "queue.editing")} value={words} onChange={(event) => { editing.onWords(event.currentTarget.value); }} autosize minRows={1} maxRows={6} />
      <Group gap="xs" justify="flex-end">
        <Button size="compact-xs" variant="default" onClick={editing.onClose}>
          {t(message === undefined ? "queue.drop" : "queue.cancel")}
        </Button>
        {message === undefined ? (
          <Button size="compact-xs" disabled={empty || busy} onClick={editing.onSendNext}>
            {t("queue.sendNext")}
          </Button>
        ) : (
          <Button size="compact-xs" disabled={(empty && message.attachments.length === 0) || busy || message.state === QUEUED_STATES.sending} onClick={editing.onSave}>
            {t("queue.save")}
          </Button>
        )}
      </Group>
    </Stack>
  );
};

/**
 * One row of the line: a waiting message, or an edit whose message has left it. Both are the same
 * row, so the field a person is writing in keeps its words and its caret when the message goes out.
 */
const Row = ({ sessionId, message, index, last, revision, change, busy, editing, onEdit }: Readonly<{ sessionId: string; message: QueuedMessage | undefined; index: number; last: boolean; revision: number; change: Change; busy: boolean; editing: Editing | null; onEdit: (message: QueuedMessage) => void }>) => {
  // An edit opened by a click moves the person into its field; one kept from before leaves the focus where it is.
  const [clicked, setClicked] = useState(false);
  // Edit gives way to its form while that is open, so closing the form hands the focus to the Edit that comes back.
  const editButton = useRef<HTMLButtonElement>(null);
  useReturnFocus(editing !== null, () => editButton.current);
  const open = () => {
    if (message === undefined) return;
    setClicked(true);
    onEdit(message);
  };
  return (
    <Stack gap={4} data-testid="queued-message" data-state={message?.state ?? "left"}>
      {message !== undefined && editing === null && <Words message={message} index={index} last={last} revision={revision} change={change} busy={busy} onEdit={open} editButton={editButton} />}
      {editing !== null && <EditForm message={message} editing={editing} focused={clicked} busy={busy} />}
      {message !== undefined && <Standing sessionId={sessionId} message={message} revision={revision} change={change} busy={busy} />}
    </Stack>
  );
};

/** The line's heading: how many wait, how they go, and the button that clears them all after a confirmation. */
const LineHead = ({ queue, change, onCleared }: Readonly<{ queue: MessageQueue; change: Change; onCleared: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.chat);
  const [clearing, setClearing] = useState(false);
  const count = queue.messages.length;
  return (
    <Group justify="space-between" gap="xs" wrap="nowrap">
      <Text size="xs" fw={600}>
        {t("queue.title", { count })}
      </Text>
      <Group gap="xs" wrap="nowrap">
        <SegmentedControl
          size="xs"
          aria-label={t("queue.mode.label")}
          value={queue.mode}
          onChange={(value) => { change({ op: "mode", mode: modeOf(value), revision: queue.revision }); }}
          data={[
            { value: QUEUE_MODES.each, label: t("queue.mode.each") },
            { value: QUEUE_MODES.together, label: t("queue.mode.together") },
          ]}
        />
        {clearing ? (
          <Group gap={4} wrap="nowrap">
            <Button
              size="compact-xs"
              color="red"
              onClick={() => {
                change({ op: "clear", revision: queue.revision }, { onSuccess: onCleared });
                setClearing(false);
              }}
            >
              {t("queue.clearConfirm", { count })}
            </Button>
            <Button size="compact-xs" variant="default" onClick={() => { setClearing(false); }}>
              {t("queue.cancel")}
            </Button>
          </Group>
        ) : (
          <Button size="compact-xs" variant="subtle" color="gray" onClick={() => { setClearing(true); }}>
            {t("queue.clear")}
          </Button>
        )}
      </Group>
    </Group>
  );
};

/**
 * The messages written while the agent was busy, above the composer, shown only while it holds
 * something: each can be edited in place, moved, sent now or removed, and all cleared after a
 * confirmation. The line is the session's, so every window shows the same one. An edit is this
 * tab's own: when its message goes out first, its words stay to be sent next or dropped.
 */
export const QueueLine = ({ sessionId, queue, events }: Readonly<{ sessionId: string; queue: MessageQueue; events: readonly KeptEvent[] }>) => {
  const { t } = useTranslation(NAMESPACES.chat);
  const failure = useFailureText();
  const change = useQueueChange(sessionId);
  const next = useSendNext(sessionId);
  const { edits, keep, letGo } = useWaitingEdits(sessionId);
  const { messages, revision } = queue;
  const waiting = messages.map((message) => message.id);
  /** The edits whose message has left the line. */
  const left = Object.keys(edits).filter((id) => !waiting.includes(id));
  if (waiting.length === 0 && left.length === 0) return null;
  // An edit refused because its message went out first is told where the edit stands.
  const told = change.variables?.op === "edit" && !waiting.includes(change.variables.id);
  const error = next.error ?? (told ? null : change.error);
  const moved = errorCodeOf(error) === ERROR_CODES.lineChanged;
  const editingOf = (id: string): Editing | null => {
    const edit = edits[id];
    if (edit === undefined) return null;
    const close = () => { letGo([id]); };
    return {
      edit,
      sent: wentOut(edit, events),
      onWords: (words) => { keep(id, { ...edit, words }); },
      onSave: () => { change.mutate({ op: "edit", id, text: edit.words, revision }, { onSuccess: close }); },
      onSendNext: () => { next.mutate({ words: edit.words, onTaken: close }); },
      onClose: close,
    };
  };
  const row = (id: string, message: QueuedMessage | undefined, index: number) => (
    <Row
      key={id}
      sessionId={sessionId}
      message={message}
      index={index}
      last={index === messages.length - 1}
      revision={revision}
      change={change.mutate}
      busy={change.isPending || next.isPending}
      editing={editingOf(id)}
      onEdit={({ text }) => { keep(id, { was: text, since: events.at(-1)?.seq ?? 0, words: text }); }}
    />
  );
  return (
    <Paper withBorder radius="md" p="xs" data-testid="queue-line" aria-label={waiting.length === 0 ? t("queue.kept") : t("queue.title", { count: waiting.length })} role="group">
      <Stack gap="xs">
        {waiting.length > 0 && <LineHead queue={queue} change={change.mutate} onCleared={() => { letGo(waiting); }} />}
        {[...left.map((id) => row(id, undefined, 0)), ...messages.map((message, index) => row(message.id, message, index))]}
        {change.data?.went === SEND_NOW_RESULTS.next && (
          <Text size="xs" c="dimmed" data-testid="queue-next">
            {t("queue.goesNext")}
          </Text>
        )}
        {error !== null && (
          <Text size="xs" c={moved ? "dimmed" : "red"} role="alert" data-testid="queue-error">
            {moved ? t("queue.changedElsewhere") : failure(error)}
          </Text>
        )}
      </Stack>
    </Paper>
  );
};
