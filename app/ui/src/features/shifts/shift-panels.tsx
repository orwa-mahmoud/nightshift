import { ConfirmButton } from "@shared/ui/ConfirmButton";
import type { ShiftDetail, ShiftMessage } from "@contracts/shifts";
import { AGENT_ROLES, MESSAGE_SENDERS, SHIFT_PLACES, SHIFT_STATES } from "@contracts/shifts";
import { ACTION_KINDS } from "@contracts/catalog";
import { NAMESPACES, QUERY_KEYS } from "@core/constants";
import { Button, Divider, Group, Paper, Stack, Text, Textarea, TextInput } from "@mantine/core";
import { requiredTextArgument, textArgument } from "@shared/catalog/arguments";
import { useAction } from "@shared/catalog/context";
import { useClick } from "@shared/catalog/use-click";
import { useFormat } from "@shared/format";
import { Section } from "@shared/ui/Section";
import { StateView } from "@shared/ui/StateView";
import { useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { useRoleCounts } from "./AgentsAtWork";
import { messageShift, stopShift } from "./api";
import { type AtWork, headcount } from "./at-work";
import { useAgentPlace } from "./agent-place";
import { Blocks } from "@shared/markdown/Blocks";
import { parseBlocks, parseInline, plainText } from "@shared/markdown/parse";
import { withKeys } from "@shared/ui/keys";

const ACTIONS = { stop: "shift.stop", message: "shift.message" } as const;

/** What the stop button asks before it stops: exactly what stops, and everyone who stops with it. */
const useStopWords = (projectId: string, shift: ShiftDetail, work: AtWork) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const { who } = useAgentPlace(projectId, shift);
  const counts = useRoleCounts();
  if (shift.role !== AGENT_ROLES.coordinator) return { label: t("actions.stopAgent"), title: t("actions.stopAgentTitle", { who }), body: t("actions.stopAgentBody") };
  const others = headcount(work) === 0 ? [] : [t("actions.stopsWith", { agents: counts(work) })];
  return { label: t("actions.stop"), title: t("actions.stopTitle", { title: plainText(parseInline(shift.title)) }), body: [t("actions.stopBody"), ...others].join(" ") };
};

/** Message or stop a running shift, or one of its agents, and its thread of messages. */
export const ShiftActions = ({ shift, projectId, work }: Readonly<{ shift: ShiftDetail; projectId: string; /** Who works on it at this moment. */ work: AtWork }>) => {
  const stopWords = useStopWords(projectId, shift, work);
  const { t } = useTranslation(NAMESPACES.shifts);
  const queryClient = useQueryClient();
  const [message, setMessage] = useState("");
  const [reason, setReason] = useState("");
  const { call, busy, error } = useClick();
  // An agent that is gone has nothing to stop and reads no message; a shift whose Coordinator is gone can still be stopped.
  const present = shift.gone === undefined || shift.role === AGENT_ROLES.coordinator;
  const live = shift.place === SHIFT_PLACES.live && shift.state === SHIFT_STATES.armed && present;
  const refresh = () =>
    void queryClient.invalidateQueries({
      queryKey: QUERY_KEYS.shifts(projectId),
    });

  useAction(
    () => ({
      descriptor: {
        key: ACTIONS.stop,
        kind: ACTION_KINDS.destructive,
        description: "Issue a stop-work order to the open shift; unfinished items stay open. On the page of one agent, only that agent stops.",
        on: { projectId, shiftId: shift.id },
        arguments: {
          type: "object",
          properties: {
            reason: {
              type: "string",
              description: "Why the shift is stopped, in one line.",
            },
          },
          required: [],
          additionalProperties: false,
        },
      },
      isAvailable: () => live,
      run: async (args) => {
        const why = textArgument(args.reason).trim();
        const result = await stopShift(projectId, shift.id, why === "" ? null : why);
        refresh();
        return result;
      },
    }),
    [projectId, shift.id, live],
  );

  useAction(
    () => ({
      descriptor: {
        key: ACTIONS.message,
        kind: ACTION_KINDS.write,
        description: "Send the open shift a message; the shift reads it at its next step.",
        on: { projectId, shiftId: shift.id },
        arguments: {
          type: "object",
          properties: { text: { type: "string", description: "The message." } },
          required: ["text"],
          additionalProperties: false,
        },
      },
      isAvailable: () => live,
      run: async (args) => {
        const result = await messageShift(projectId, shift.id, requiredTextArgument(args, "text"));
        refresh();
        return result;
      },
    }),
    [projectId, shift.id, live],
  );


  const messages = shift.messages?.messages ?? [];
  if (!live && messages.length === 0) return null;
  return (
    <Section title={live ? t("actions.message") : t("sections.messages")}>
      <MessageThread messages={messages} />
      {live && (
        <>
          <Textarea aria-label={t("actions.message")} value={message} onChange={(event) => { setMessage(event.currentTarget.value); }} placeholder={t("actions.messagePlaceholder")} autosize minRows={2} dir="auto" />
          <Group justify="flex-end">
            <Button size="xs" loading={busy === ACTIONS.message} disabled={message.trim() === ""} onClick={() => { call(ACTIONS.message, { text: message }, () => { setMessage(""); }); }}>
              {t("actions.send")}
            </Button>
          </Group>
          <Divider />
          <ConfirmButton
            size="xs"
            variant="light"
            loading={busy === ACTIONS.stop}
            {...stopWords}
            body={
              <Stack gap="sm">
                {stopWords.body}
                <TextInput label={t("actions.stopReason")} value={reason} onChange={(event) => { setReason(event.currentTarget.value); }} dir="auto" />
              </Stack>
            }
            onConfirm={() => { call(ACTIONS.stop, { reason }, () => { setReason(""); }); }}
          />
        </>
      )}
      {error !== null && <StateView state={{ kind: "failed", message: error }} />}
    </Section>
  );
};

/** The shift's messages, the person's and the shift's replies, oldest first. */
export const MessageThread = ({ messages }: Readonly<{ messages: readonly ShiftMessage[] }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const format = useFormat();
  if (messages.length === 0) return null;
  return (
    <Stack gap="xs" data-testid="shift-messages">
      {withKeys(messages, (message) => `${message.from} ${message.time}`).map(({ key, item: message }) => (
        <Paper
          key={key}
          withBorder
          p="xs"
          radius="md"
          style={{
            borderInlineStart: `4px solid var(--mantine-color-${message.from === MESSAGE_SENDERS.owner ? "blue" : "teal"}-6)`,
          }}
        >
          <Text size="xs" c="dimmed">
            {t(`from.${message.from}`)} · {format.dateTime(message.time)}
          </Text>
          <Blocks blocks={parseBlocks(message.text)} />
        </Paper>
      ))}
    </Stack>
  );
};
