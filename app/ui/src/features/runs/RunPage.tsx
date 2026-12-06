import type { ItemState, ReceiptDocument, RunDiffResponse, RunItem } from "@contracts/runs";
import { ITEM_STATES, RUN_PATHS } from "@contracts/runs";
import { ACTION_KINDS } from "@contracts/catalog";
import { NAMESPACES } from "@core/constants";
import { Badge, Button, Code, Group, Paper, ScrollArea, SimpleGrid, Stack, Text, Tooltip } from "@mantine/core";
import { getJson } from "@shared/api/client";
import { fillPath } from "@shared/api/paths";
import { useAction } from "@shared/catalog/context";
import { useFormat } from "@shared/format";
import { PageToolbar } from "@shared/ui/PageToolbar";
import { QueryState } from "@shared/ui/QueryState";
import { readableMarkdown } from "@shared/ui/readable-markdown";
import { StateView } from "@shared/ui/StateView";
import surfaces from "@shared/ui/surfaces.module.css";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { useNavigate, useParams } from "react-router";
import { RUNS_PAGE_PATHS } from "./paths";
import { useRun, useRunDiff } from "./api";
import { RUN_STATE_COLORS } from "./RunsPanel";
import { ReceiptDrawer, RunActions, Section } from "./run-panels";
import { withKeys } from "@shared/ui/keys";

/** How much of a patch an agent reads back from run.diff, so a large change does not flood its context. */
const AGENT_PATCH_CHARS = 20_000;

const ITEM_COLORS: Readonly<Record<ItemState, string>> = {
  [ITEM_STATES.open]: "gray",
  [ITEM_STATES.ticked]: "teal",
  [ITEM_STATES.stopped]: "orange",
};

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
      onClick={() => { if (item.receiptId !== null) onOpen(item.receiptId); }}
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

/** What the run changed on its branch, read from Git when the person or an agent asks for it. */
const Changes = ({ projectId, runId, shown, onShow }: Readonly<{ projectId: string; runId: string; shown: boolean; onShow: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.runs);
  const diff = useRunDiff(projectId, runId, shown);
  if (!shown) {
    return (
      <Group>
        <Button size="xs" variant="light" onClick={onShow}>
          {t("changes.show")}
        </Button>
      </Group>
    );
  }
  const data = diff.data;
  return (
    <QueryState isPending={diff.isPending} error={diff.error} onRetry={() => void diff.refetch()}>
      {data?.diff === null && <StateView state={{ kind: "failed", message: data.problem ?? "" }} />}
      {data?.diff != null && (
        <Stack gap="xs" data-testid="run-changes">
          <Text size="xs" c="dimmed" dir="ltr">
            {t("changes.range", { branch: data.diff.branch, base: data.diff.base.slice(0, 8) })}
          </Text>
          {data.diff.patch === "" ? (
            <Text size="sm" c="dimmed">
              {t("changes.none")}
            </Text>
          ) : (
            <>
              <Code block dir="ltr">
                {data.diff.stat}
              </Code>
              <ScrollArea.Autosize mah={480}>
                <Code block dir="ltr" style={{ whiteSpace: "pre" }}>
                  {data.diff.patch}
                </Code>
              </ScrollArea.Autosize>
              {data.diff.truncated && (
                <Text size="xs" c="dimmed">
                  {t("changes.truncated")}
                </Text>
              )}
            </>
          )}
        </Stack>
      )}
    </QueryState>
  );
};

/** One run: its items as boxes, its time and tokens, receipts, evidence, snags, shift log and helpers. */
export const RunPage = () => {
  const { t } = useTranslation(NAMESPACES.runs);
  const { projectId = "", runId = "" } = useParams();
  const navigate = useNavigate();
  const floorPath = fillPath(RUNS_PAGE_PATHS.floor, { projectId, runId });

  useAction(
    () => ({
      descriptor: {
        key: "run.floor",
        kind: ACTION_KINDS.navigate,
        description: "Show the open run on the 3D floor, where its night replays from its timeline.",
        arguments: { type: "object", properties: {}, required: [], additionalProperties: false },
      },
      run: async () => navigate(floorPath),
    }),
    [floorPath, navigate],
  );
  const run = useRun(projectId, runId);
  const format = useFormat();
  const [receiptId, setReceiptId] = useState<string | null>(null);
  const [changesShown, setChangesShown] = useState(false);
  const receiptIds = run.data?.receipts.map((receipt) => receipt.id) ?? [];

  useAction(
    () => ({
      descriptor: {
        key: "run.receipt",
        kind: ACTION_KINDS.navigate,
        description: "Open one of the open run's receipts: what was done for an item, how it was checked, and what is still open.",
        arguments: {
          type: "object",
          properties: { receiptId: { type: "string", enum: receiptIds.length === 0 ? [""] : receiptIds, description: "The receipt." } },
          required: ["receiptId"],
          additionalProperties: false,
        },
      },
      isAvailable: () => receiptIds.length > 0,
      run: async (args) => {
        const id = String(args.receiptId);
        setReceiptId(id);
        // The agent reads what the person now sees in the drawer.
        const receipt = await getJson<ReceiptDocument>(fillPath(RUN_PATHS.receipt, { projectId, runId, receiptId: id }));
        return { id, text: readableMarkdown(receipt.markdown) };
      },
    }),
    [receiptIds.join("|"), projectId, runId],
  );

  useAction(
    () => ({
      descriptor: {
        key: "run.diff",
        kind: ACTION_KINDS.navigate,
        description: "Show what the open run changed on its branch since it started.",
        arguments: { type: "object", properties: {}, required: [], additionalProperties: false },
      },
      isAvailable: () => run.data !== undefined,
      run: async () => {
        setChangesShown(true);
        const read = await getJson<RunDiffResponse>(fillPath(RUN_PATHS.diff, { projectId, runId }));
        if (read.diff === null) return { problem: read.problem };
        // The agent gets the summary and the start of the patch; the person sees all of it on the page.
        return { branch: read.diff.branch, base: read.diff.base, stat: read.diff.stat, patch: read.diff.patch.slice(0, AGENT_PATCH_CHARS), cut: read.diff.truncated || read.diff.patch.length > AGENT_PATCH_CHARS };
      },
    }),
    [run.data !== undefined, projectId, runId],
  );
  const data = run.data;

  return (
    <QueryState isPending={run.isPending} error={run.error} onRetry={() => void run.refetch()}>
      {data !== undefined && (
        <Stack gap="md">
          <PageToolbar
            name={data.title}
            actions={
              <Group gap="xs">
              <Button size="xs" variant="light" onClick={() => void navigate(floorPath)}>
                {t("floor.open")}
              </Button>
              <Badge variant="light" color={RUN_STATE_COLORS[data.state]}>
                {t(`state.${data.state}`)}
              </Badge>
              </Group>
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
                <Button key={receipt.id} variant="subtle" size="xs" justify="flex-start" onClick={() => { setReceiptId(receipt.id); }}>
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
            {withKeys(data.snags?.entries ?? [], (entry) => entry.text).map(({ key, item }) => (
              <Text key={key} size="sm">
                {item.text}
              </Text>
            ))}
          </Section>
          <Section title={t("sections.changes")}>
            <Changes projectId={projectId} runId={runId} shown={changesShown} onShow={() => { setChangesShown(true); }} />
          </Section>
          <Section title={t("sections.log")}>
            <ScrollArea.Autosize mah={320}>
              <Code block dir="ltr" style={{ whiteSpace: "pre-wrap" }}>
                {(data.shiftLog?.lines ?? []).join("\n")}
              </Code>
            </ScrollArea.Autosize>
          </Section>
          <ReceiptDrawer projectId={projectId} runId={runId} receiptId={receiptId} onClose={() => { setReceiptId(null); }} />
        </Stack>
      )}
    </QueryState>
  );
};
