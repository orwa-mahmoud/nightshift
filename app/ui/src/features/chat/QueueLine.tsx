import { ERROR_CODES } from "@contracts/api";
import type { ArgumentField } from "@contracts/catalog";
import { ACTION_KINDS, NO_ARGUMENTS } from "@contracts/catalog";
import type { MessageQueue, QueueChange, QueuedMessage, QueueResponse } from "@contracts/chat";
import { CHAT_PATHS, QUEUE_MODES, QUEUED_STATES, SEND_NOW_RESULTS } from "@contracts/chat";
import { NAMESPACES, QUERY_KEYS } from "@core/constants";
import { leftToRight } from "@core/direction";
import { ActionIcon, Alert, Button, Group, Paper, SegmentedControl, Stack, Text, Textarea, Tooltip } from "@mantine/core";
import { errorCodeOf, sendJson } from "@shared/api/client";
import { useFailureText } from "@shared/api/failure";
import type { ActionDefinition } from "@shared/catalog/catalog";
import { enumOf, requiredTextArgument, textArgument, wholeNumberArgument } from "@shared/catalog/arguments";
import { useAction } from "@shared/catalog/context";
import { useReturnFocus } from "@shared/hooks/use-return-focus";
import { IconArrowDown, IconArrowUp, IconPencil, IconSend, IconTrash } from "@tabler/icons-react";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { type ReactNode, type Ref, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { AttachmentChip, useAttachmentStatus } from "./attachments";
import { onSession } from "./on-session";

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

const Waiting = ({ sessionId, message, index, last, revision, change, busy }: Readonly<{ sessionId: string; message: QueuedMessage; index: number; last: boolean; revision: number; change: Change; busy: boolean }>) => {
  const { t } = useTranslation(NAMESPACES.chat);
  const [draft, setDraft] = useState<string | null>(null);
  const uncertain = message.state === QUEUED_STATES.uncertain;
  const held = message.state === QUEUED_STATES.held;
  const going = message.state === QUEUED_STATES.sending;
  // Edit gives way to its form while that is open, so closing the form hands the focus to the Edit that comes back.
  const editButton = useRef<HTMLButtonElement>(null);
  useReturnFocus(draft !== null, () => editButton.current);
  const act = (label: string, icon: ReactNode, onClick: () => void, disabled = false, ref?: Ref<HTMLButtonElement>) => (
    <Tooltip label={label}>
      <ActionIcon ref={ref} size="sm" variant="subtle" color="gray" aria-label={label} onClick={onClick} disabled={busy || going || disabled}>
        {icon}
      </ActionIcon>
    </Tooltip>
  );
  return (
    <Stack gap={4} data-testid="queued-message" data-state={message.state}>
      {draft === null ? (
        <Group gap={4} wrap="nowrap" align="flex-start">
          <Text size="sm" dir="auto" style={{ flex: 1, minWidth: 0, whiteSpace: "pre-wrap", overflowWrap: "anywhere" }}>
            {message.text}
          </Text>
          {!uncertain && (
            <Group gap={0} wrap="nowrap" style={{ flex: "none" }}>
              {act(t("queue.edit"), <IconPencil size={ICON} />, () => { setDraft(message.text); }, false, editButton)}
              {!held && act(t("queue.up"), <IconArrowUp size={ICON} />, () => { change({ op: "move", id: message.id, to: index - 1, revision }); }, index === 0)}
              {!held && act(t("queue.down"), <IconArrowDown size={ICON} />, () => { change({ op: "move", id: message.id, to: index + 1, revision }); }, last)}
              {!held && act(t("queue.sendNow"), <IconSend size={ICON} />, () => { change({ op: "send-now", id: message.id, revision }); })}
              {act(t("queue.remove"), <IconTrash size={ICON} />, () => { change({ op: "remove", id: message.id, revision }); })}
            </Group>
          )}
        </Group>
      ) : (
        <Stack gap={4}>
          <Textarea dir="auto" autoFocus aria-label={t("queue.editing")} value={draft} onChange={(event) => { setDraft(event.currentTarget.value); }} autosize minRows={1} maxRows={6} />
          <Group gap="xs" justify="flex-end">
            <Button size="compact-xs" variant="default" onClick={() => { setDraft(null); }}>
              {t("queue.cancel")}
            </Button>
            <Button
              size="compact-xs"
              disabled={(draft.trim() === "" && message.attachments.length === 0) || busy || going}
              onClick={() => { change({ op: "edit", id: message.id, text: draft, revision }, { onSuccess: () => { setDraft(null); } }); }}
            >
              {t("queue.save")}
            </Button>
          </Group>
        </Stack>
      )}
      <Carried message={message} sessionId={sessionId} />
      {held && <Held message={message} revision={revision} change={change} busy={busy} />}
      {going && (
        <Text size="xs" c="dimmed">
          {t("queue.going")}
        </Text>
      )}
      {uncertain && (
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
    </Stack>
  );
};

/**
 * The messages written while the agent was busy, above the composer, shown only while it holds
 * something: each can be edited in place, moved, sent now or removed, and all cleared after a
 * confirmation. The line is the session's, so every window shows the same one.
 */
export const QueueLine = ({ sessionId, queue }: Readonly<{ sessionId: string; queue: MessageQueue }>) => {
  const { t } = useTranslation(NAMESPACES.chat);
  const failure = useFailureText();
  const change = useQueueChange(sessionId);
  const [clearing, setClearing] = useState(false);
  if (queue.messages.length === 0) return null;
  const moved = errorCodeOf(change.error) === ERROR_CODES.lineChanged;
  return (
    <Paper withBorder radius="md" p="xs" data-testid="queue-line" aria-label={t("queue.title", { count: queue.messages.length })} role="group">
      <Stack gap="xs">
        <Group justify="space-between" gap="xs" wrap="nowrap">
          <Text size="xs" fw={600}>
            {t("queue.title", { count: queue.messages.length })}
          </Text>
          <Group gap="xs" wrap="nowrap">
            <SegmentedControl
              size="xs"
              aria-label={t("queue.mode.label")}
              value={queue.mode}
              onChange={(value) => { change.mutate({ op: "mode", mode: modeOf(value), revision: queue.revision }); }}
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
                    change.mutate({ op: "clear", revision: queue.revision });
                    setClearing(false);
                  }}
                >
                  {t("queue.clearConfirm", { count: queue.messages.length })}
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
        {queue.messages.map((message, index) => (
          <Waiting key={message.id} sessionId={sessionId} message={message} index={index} last={index === queue.messages.length - 1} revision={queue.revision} change={change.mutate} busy={change.isPending} />
        ))}
        {change.data?.went === SEND_NOW_RESULTS.next && (
          <Text size="xs" c="dimmed" data-testid="queue-next">
            {t("queue.goesNext")}
          </Text>
        )}
        {change.error !== null && (
          <Text size="xs" c={moved ? "dimmed" : "red"} role="alert" data-testid="queue-error">
            {moved ? t("queue.changedElsewhere") : failure(change.error)}
          </Text>
        )}
      </Stack>
    </Paper>
  );
};
