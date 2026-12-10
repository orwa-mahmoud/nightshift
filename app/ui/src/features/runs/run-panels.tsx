import type { RunDetail, RunMessage } from "@contracts/runs";
import { MESSAGE_SENDERS, RUN_STATES } from "@contracts/runs";
import { ACTION_KINDS } from "@contracts/catalog";
import { NAMESPACES, QUERY_KEYS } from "@core/constants";
import { Button, Card, Code, Drawer, Group, Paper, Stack, Text, Textarea, TextInput, Title } from "@mantine/core";
import { ApiError } from "@shared/api/client";
import { clickCall, useAction, useCatalog } from "@shared/catalog/context";
import { useFormat } from "@shared/format";
import { QueryState } from "@shared/ui/QueryState";
import { readableMarkdown } from "@shared/ui/readable-markdown";
import { StateView } from "@shared/ui/StateView";
import surfaces from "@shared/ui/surfaces.module.css";
import { useQueryClient } from "@tanstack/react-query";
import { type ReactNode, useState } from "react";
import { useTranslation } from "react-i18next";
import { messageRun, stopRun, useReceipt } from "./api";
import { withKeys } from "@shared/ui/keys";
import { useReceiptProblem } from "@shared/catalog/receipt-problem";

/** A titled card, as the run's sections use. */
export const Section = ({ title, children }: Readonly<{ title: string; children: ReactNode }>) => (
  <Card padding="md" className={surfaces.glass}>
    <Stack gap="xs">
      <Title order={2} size="h4">
        {title}
      </Title>
      {children}
    </Stack>
  </Card>
);

/** One receipt, opened beside the run or the floor. */
export const ReceiptDrawer = ({
  projectId,
  runId,
  receiptId,
  onClose,
}: Readonly<{
  projectId: string;
  runId: string;
  receiptId: string | null;
  onClose: () => void;
}>) => {
  const receipt = useReceipt(projectId, runId, receiptId);
  return (
    <Drawer opened={receiptId !== null} onClose={onClose} position="right" size="xl" title={receiptId ?? ""}>
      <QueryState isPending={receipt.isPending && receiptId !== null} error={receipt.error} hasData={receipt.data !== undefined} onRetry={() => void receipt.refetch()}>
        <Code block style={{ whiteSpace: "pre-wrap" }}>
          {readableMarkdown(receipt.data?.markdown ?? "")}
        </Code>
      </QueryState>
    </Drawer>
  );
};

/** Message or stop a running shift, and its thread of messages. */
export const RunActions = ({ run, projectId }: Readonly<{ run: RunDetail; projectId: string }>) => {
  const { t } = useTranslation(NAMESPACES.runs);
  const { t: tCommon } = useTranslation();
  const catalog = useCatalog();
  const problemOf = useReceiptProblem();
  const queryClient = useQueryClient();
  const [message, setMessage] = useState("");
  const [reason, setReason] = useState("");
  const [error, setError] = useState<string | null>(null);
  const live = run.place === "live" && run.state === RUN_STATES.armed;
  const refresh = () =>
    void queryClient.invalidateQueries({
      queryKey: QUERY_KEYS.runs(projectId),
    });

  useAction(
    () => ({
      descriptor: {
        key: "run.stop",
        kind: ACTION_KINDS.destructive,
        description: "Issue a stop-work order to the open run; unfinished items stay open.",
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
        const result = await stopRun(projectId, run.id, typeof args.reason === "string" && args.reason !== "" ? args.reason : null);
        refresh();
        return result;
      },
    }),
    [projectId, run.id, live],
  );

  useAction(
    () => ({
      descriptor: {
        key: "run.message",
        kind: ACTION_KINDS.write,
        description: "Send the open run a message; the shift reads it at its next step.",
        arguments: {
          type: "object",
          properties: { text: { type: "string", description: "The message." } },
          required: ["text"],
          additionalProperties: false,
        },
      },
      isAvailable: () => live,
      run: async (args) => messageRun(projectId, run.id, String(args.text)),
    }),
    [projectId, run.id, live],
  );

  const call = (key: string, args: Record<string, unknown>, after: () => void) => {
    setError(null);
    catalog.execute(clickCall(key, args)).then(
      (receipt) => {
        if (receipt.status === "executed") after();
        else setError(problemOf(receipt));
      },
      (cause: unknown) => { setError(cause instanceof ApiError ? tCommon(`errors.${cause.code}`) : String(cause)); },
    );
  };

  const messages = run.messages?.messages ?? [];
  if (!live && messages.length === 0) return null;
  return (
    <Section title={live ? t("actions.message") : t("sections.messages")}>
      <MessageThread messages={messages} />
      {live && (
        <>
          <Textarea value={message} onChange={(event) => { setMessage(event.currentTarget.value); }} placeholder={t("actions.messagePlaceholder")} autosize minRows={2} />
          <Group justify="space-between">
            <Group gap="xs">
              <TextInput size="xs" value={reason} onChange={(event) => { setReason(event.currentTarget.value); }} placeholder={t("actions.stopReason")} />
              <Button size="xs" color="red" variant="light" onClick={() => { call("run.stop", reason === "" ? {} : { reason }, () => { setReason(""); }); }}>
                {t("actions.stop")}
              </Button>
            </Group>
            <Button size="xs" disabled={message.trim() === ""} onClick={() => { call("run.message", { text: message }, () => { setMessage(""); }); }}>
              {t("actions.send")}
            </Button>
          </Group>
        </>
      )}
      {error !== null && <StateView state={{ kind: "failed", message: error }} />}
    </Section>
  );
};

/** The run's messages, the person's and the shift's replies, oldest first. */
export const MessageThread = ({ messages }: Readonly<{ messages: readonly RunMessage[] }>) => {
  const { t } = useTranslation(NAMESPACES.runs);
  const format = useFormat();
  if (messages.length === 0) return null;
  return (
    <Stack gap="xs" data-testid="run-messages">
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
          <Text size="sm" style={{ whiteSpace: "pre-wrap" }}>
            {message.text}
          </Text>
        </Paper>
      ))}
    </Stack>
  );
};
