import type { ItemState, RunDetail, RunItem, RunMessage } from "@contracts/runs";
import { ITEM_STATES, MESSAGE_SENDERS, RUN_STATES } from "@contracts/runs";
import { ACTION_KINDS } from "@contracts/catalog";
import { NAMESPACES, QUERY_KEYS } from "@core/constants";
import { Badge, Button, Card, Code, Drawer, Group, Paper, ScrollArea, SimpleGrid, Stack, Text, Textarea, TextInput, Title, Tooltip } from "@mantine/core";
import { ApiError } from "@shared/api/client";
import { clickCall, useAction, useCatalog } from "@shared/catalog/context";
import { useFormat } from "@shared/format";
import { PageToolbar } from "@shared/ui/PageToolbar";
import { QueryState } from "@shared/ui/QueryState";
import { readableMarkdown } from "@shared/ui/readable-markdown";
import { StateView } from "@shared/ui/StateView";
import surfaces from "@shared/ui/surfaces.module.css";
import { useQueryClient } from "@tanstack/react-query";
import { type ReactNode, useState } from "react";
import { useTranslation } from "react-i18next";
import { useParams } from "react-router";
import { messageRun, stopRun, useReceipt, useRun } from "./api";
import { RUN_STATE_COLORS } from "./RunsPanel";

const ITEM_COLORS: Readonly<Record<ItemState, string>> = {
  [ITEM_STATES.open]: "gray",
  [ITEM_STATES.ticked]: "teal",
  [ITEM_STATES.stopped]: "orange",
};

const Section = ({ title, children }: Readonly<{ title: string; children: ReactNode }>) => (
  <Card padding="md" className={surfaces.glass}>
    <Stack gap="xs">
      <Title order={2} size="h4">
        {title}
      </Title>
      {children}
    </Stack>
  </Card>
);

const Stat = ({ label, value }: Readonly<{ label: string; value: string }>) => (
  <Stack gap={0}>
    <Text size="xs" c="dimmed">
      {label}
    </Text>
    <Text fw={600}>{value}</Text>
  </Stack>
);

/** One item as a box, coloured by its state; a click opens its receipt. */
const ItemBox = ({ item, onOpen }: Readonly<{ item: RunItem; onOpen: (receiptId: string) => void }>) => {
  const { t } = useTranslation(NAMESPACES.runs);
  const box = (
    <Paper
      withBorder
      p="xs"
      radius="md"
      className={surfaces.lift}
      style={{
        borderInlineStart: `4px solid var(--mantine-color-${ITEM_COLORS[item.state]}-6)`,
        cursor: item.receiptId === null ? "default" : "pointer",
      }}
      onClick={() => item.receiptId !== null && onOpen(item.receiptId)}
      data-testid="run-item"
    >
      <Text size="xs" c="dimmed">
        {item.number} · {t(`item.${item.state}`)}
      </Text>
      <Text size="sm" lineClamp={2}>
        {item.title}
      </Text>
    </Paper>
  );
  return item.receiptId === null ? box : <Tooltip label={t("actions.openReceipt")}>{box}</Tooltip>;
};

const ReceiptDrawer = ({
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
      <QueryState isPending={receipt.isPending && receiptId !== null} error={receipt.error} onRetry={() => void receipt.refetch()}>
        <Code block style={{ whiteSpace: "pre-wrap" }}>
          {readableMarkdown(receipt.data?.markdown ?? "")}
        </Code>
      </QueryState>
    </Drawer>
  );
};

const RunActions = ({ run, projectId }: Readonly<{ run: RunDetail; projectId: string }>) => {
  const { t } = useTranslation(NAMESPACES.runs);
  const { t: tCommon } = useTranslation();
  const catalog = useCatalog();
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
        const result = await stopRun(projectId, run.id, typeof args["reason"] === "string" && args["reason"] !== "" ? args["reason"] : null);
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
      run: async (args) => messageRun(projectId, run.id, String(args["text"])),
    }),
    [projectId, run.id, live],
  );

  const call = (key: string, args: Record<string, unknown>, after: () => void) => {
    setError(null);
    catalog.execute(clickCall(key, args)).then(
      (receipt) => {
        if (receipt.status === "executed") after();
        else setError(receipt.detail ?? receipt.reason ?? receipt.status);
      },
      (cause: unknown) => setError(cause instanceof ApiError ? tCommon(`errors.${cause.code}`) : String(cause)),
    );
  };

  const messages = run.messages?.messages ?? [];
  if (!live && messages.length === 0) return null;
  return (
    <Section title={live ? t("actions.message") : t("sections.messages")}>
      <MessageThread messages={messages} />
      {live && (
        <>
          <Textarea value={message} onChange={(event) => setMessage(event.currentTarget.value)} placeholder={t("actions.messagePlaceholder")} autosize minRows={2} />
          <Group justify="space-between">
            <Group gap="xs">
              <TextInput size="xs" value={reason} onChange={(event) => setReason(event.currentTarget.value)} placeholder={t("actions.stopReason")} />
              <Button size="xs" color="red" variant="light" onClick={() => call("run.stop", reason === "" ? {} : { reason }, () => setReason(""))}>
                {t("actions.stop")}
              </Button>
            </Group>
            <Button size="xs" disabled={message.trim() === ""} onClick={() => call("run.message", { text: message }, () => setMessage(""))}>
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
const MessageThread = ({ messages }: Readonly<{ messages: readonly RunMessage[] }>) => {
  const { t } = useTranslation(NAMESPACES.runs);
  const format = useFormat();
  if (messages.length === 0) return null;
  return (
    <Stack gap="xs" data-testid="run-messages">
      {messages.map((message, index) => (
        <Paper
          key={index}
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

/** One run: its items as boxes, its time and tokens, receipts, evidence, snags, shift log and helpers. */
export const RunPage = () => {
  const { t } = useTranslation(NAMESPACES.runs);
  const { projectId = "", runId = "" } = useParams();
  const run = useRun(projectId, runId);
  const format = useFormat();
  const [receiptId, setReceiptId] = useState<string | null>(null);
  const data = run.data;

  return (
    <QueryState isPending={run.isPending} error={run.error} onRetry={() => void run.refetch()}>
      {data !== undefined && (
        <Stack gap="md">
          <PageToolbar
            name={data.title}
            actions={
              <Badge variant="light" color={RUN_STATE_COLORS[data.state]}>
                {t(`state.${data.state}`)}
              </Badge>
            }
          />
          <Section title={t("sections.items")}>
            <Group gap="xl">
              <Stat label={t("stats.working")} value={format.duration(data.time.workingSeconds)} />
              <Stat label={t("stats.paused")} value={format.duration(data.time.pausedSeconds)} />
              <Stat label={t("stats.input")} value={format.number(data.tokens.input)} />
              <Stat label={t("stats.output")} value={format.number(data.tokens.output)} />
              <Stat label={t("stats.models")} value={data.models.map((model) => `${model.host} · ${model.model}`).join(", ") || t("none")} />
            </Group>
            <SimpleGrid cols={{ base: 1, sm: 2, md: 3, lg: 4 }} spacing="xs">
              {data.items.map((item) => (
                <ItemBox key={item.id} item={item} onOpen={setReceiptId} />
              ))}
            </SimpleGrid>
          </Section>
          <RunActions run={data} projectId={projectId} />
          {data.helpers.length > 0 && (
            <Section title={t("sections.helpers")}>
              {data.helpers.map((helper) => (
                <Text key={helper.id} size="sm">
                  {helper.title} · {t(`state.${helper.state}`)} · {helper.models.map((model) => model.model).join(", ")}
                </Text>
              ))}
            </Section>
          )}
          <SimpleGrid cols={{ base: 1, md: 2 }} spacing="md">
            <Section title={t("sections.receipts")}>
              {data.receipts.length === 0 && <Text c="dimmed">{t("none")}</Text>}
              {data.receipts.map((receipt) => (
                <Button key={receipt.id} variant="subtle" size="xs" justify="flex-start" onClick={() => setReceiptId(receipt.id)}>
                  {receipt.id}
                </Button>
              ))}
            </Section>
            <Section title={t("sections.evidence")}>
              {data.evidence.length === 0 && <Text c="dimmed">{t("none")}</Text>}
              {data.evidence.map((item) => (
                <Text key={item.id} size="sm" ff="monospace" dir="ltr">
                  {item.path}
                </Text>
              ))}
            </Section>
          </SimpleGrid>
          <Section title={t("sections.snags")}>
            {(data.snags?.entries.length ?? 0) === 0 && <Text c="dimmed">{t("none")}</Text>}
            {data.snags?.entries.map((entry, index) => (
              <Text key={index} size="sm">
                {entry.text}
              </Text>
            ))}
          </Section>
          <Section title={t("sections.log")}>
            <ScrollArea.Autosize mah={320}>
              <Code block dir="ltr" style={{ whiteSpace: "pre-wrap" }}>
                {(data.shiftLog?.lines ?? []).join("\n")}
              </Code>
            </ScrollArea.Autosize>
          </Section>
          <ReceiptDrawer projectId={projectId} runId={runId} receiptId={receiptId} onClose={() => setReceiptId(null)} />
        </Stack>
      )}
    </QueryState>
  );
};
