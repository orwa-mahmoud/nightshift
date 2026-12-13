import type { FindingKind, ReceiptLink, RunDetail, RunFinding } from "@contracts/runs";
import { FINDING_KINDS, ITEM_STATES, RECEIPT_KINDS, REVIEW_STANDINGS, RUN_PLACES, RUN_STATES } from "@contracts/runs";
import { NAMESPACES } from "@core/constants";
import { Badge, Button, Group, List, Paper, SimpleGrid, Stack, Text } from "@mantine/core";
import type { BlockContext } from "@shared/markdown/Blocks";
import { Blocks } from "@shared/markdown/Blocks";
import { parseBlocks } from "@shared/markdown/parse";
import { useReceipt } from "@shared/records/api";
import { recordFileUrl } from "@shared/records/paths";
import type { ReceiptNeighbour } from "@shared/records/ReceiptView";
import { ReceiptView } from "@shared/records/ReceiptView";
import type { ReaderSurface, RecordEntry } from "@shared/records/RecordReader";
import { RecordReader } from "@shared/records/RecordReader";
import { ShiftLogView } from "@shared/records/ShiftLogView";
import { SummaryCards } from "@shared/records/SummaryCards";
import { withKeys } from "@shared/ui/keys";
import { Section } from "@shared/ui/Section";
import { QueryState } from "@shared/ui/QueryState";
import { IconAlertTriangle, IconCircleCheck, IconCircleX, IconGavel, IconListNumbers } from "@tabler/icons-react";
import { type ReactNode, useMemo } from "react";
import { useTranslation } from "react-i18next";

const MARKDOWN_FILE = /\.md$/i;

/**
 * A run's receipts in the order a person reads them: each item's receipt in item order, then
 * receipts that belong to no item, then the morning pages and the shift's other pages.
 */
export const receiptOrder = (run: RunDetail): readonly ReceiptLink[] => {
  const place = new Map(run.items.map((item, index) => [item.id, index]));
  const rank = (receipt: ReceiptLink): number => {
    if (receipt.kind === RECEIPT_KINDS.morning) return run.items.length + 1;
    if (receipt.kind === RECEIPT_KINDS.page) return run.items.length + 2;
    return receipt.itemId === null ? run.items.length : (place.get(receipt.itemId) ?? run.items.length);
  };
  return run.receipts.toSorted((left, right) => rank(left) - rank(right) || left.id.localeCompare(right.id));
};

/** What a receipt is called in a list: its item's number and title, else its own name. */
export const receiptLabel = (run: RunDetail, receipt: ReceiptLink): string => {
  const item = run.items.find((candidate) => candidate.id === receipt.itemId);
  return item === undefined ? receipt.id : `${String(item.number)}. ${item.title}`;
};

/** One file of the run's receipts folder, read and laid out for what it is. */
const ReceiptRecord = ({ projectId, run, receiptId, neighbours, onOpen }: Readonly<{ projectId: string; run: RunDetail; receiptId: string; neighbours: { previous: ReceiptNeighbour | null; next: ReceiptNeighbour | null }; onOpen: (receiptId: string) => void }>) => {
  const receipt = useReceipt(projectId, run.id, receiptId);
  const data = receipt.data;
  const folder = data === undefined ? "" : data.path.slice(0, Math.max(data.path.lastIndexOf("/"), 0));
  const pageContext = useMemo<BlockContext>(
    () => ({
      link: (href) => {
        const path = href.replace(/^\.\//, "");
        if (!MARKDOWN_FILE.test(path) || path.includes("..")) return null;
        const sibling = path.replace(MARKDOWN_FILE, "");
        return run.receipts.some((entry) => entry.id === sibling) ? { onClick: () => { onOpen(sibling); } } : { href: recordFileUrl(projectId, `${folder}/${path}`) };
      },
    }),
    [run.receipts, projectId, folder, onOpen],
  );
  return (
    <QueryState isPending={receipt.isPending} error={receipt.error} hasData={data !== undefined} onRetry={() => void receipt.refetch()}>
      {data !== undefined &&
        (data.kind === RECEIPT_KINDS.receipt ? (
          <ReceiptView projectId={projectId} runId={run.id} receipt={data} run={run} previous={neighbours.previous} next={neighbours.next} onOpenReceipt={onOpen} />
        ) : (
          <SummaryCards markdown={data.markdown} context={pageContext} />
        ))}
    </QueryState>
  );
};

/** The run's receipts, one open at a time beside the page or filling the screen, in reading order. */
export const ReceiptReader = ({ projectId, run, receiptId, onOpen, surface }: Readonly<{ projectId: string; run: RunDetail; receiptId: string | null; onOpen: (receiptId: string | null) => void; surface?: ReaderSurface }>) => {
  const entries = useMemo<readonly RecordEntry[]>(() => {
    const ordered = receiptOrder(run);
    const items = ordered.filter((receipt) => receipt.kind === RECEIPT_KINDS.receipt);
    const neighbour = (receipt: ReceiptLink | undefined): ReceiptNeighbour | null => (receipt === undefined ? null : { id: receipt.id, label: receiptLabel(run, receipt) });
    return ordered.map((receipt) => {
      const at = items.indexOf(receipt);
      const neighbours = { previous: at < 0 ? null : neighbour(items[at - 1]), next: at < 0 ? null : neighbour(items[at + 1]) };
      return {
        key: receipt.id,
        title: receiptLabel(run, receipt),
        filePath: receipt.path,
        render: () => <ReceiptRecord projectId={projectId} run={run} receiptId={receipt.id} neighbours={neighbours} onOpen={onOpen} />,
      };
    });
  }, [run, projectId, onOpen]);
  return <RecordReader projectId={projectId} entries={entries} openKey={receiptId} onOpen={onOpen} surface={surface} />;
};

/** The run's logs a reader opens: its snag log and its shift log. */
export const LOG_RECORDS = { snags: "snags", shiftLog: "shift-log" } as const;
export type LogRecord = (typeof LOG_RECORDS)[keyof typeof LOG_RECORDS];

/** The snags a run logged, each on its own card. */
export const Snags = ({ run }: Readonly<{ run: RunDetail }>) => {
  const { t } = useTranslation(NAMESPACES.runs);
  const entries = run.snags?.entries ?? [];
  if (entries.length === 0) return <Text c="dimmed">{t("none")}</Text>;
  return (
    <Stack gap="xs" data-testid="run-snags">
      {withKeys(entries, (entry) => entry.text).map(({ key, item: entry }) => (
        <Paper key={key} withBorder radius="md" p="sm" data-testid="snag-card">
          <Blocks blocks={parseBlocks(entry.text)} />
        </Paper>
      ))}
    </Stack>
  );
};

/** The run's snag log and shift log, one open at a time, the shift log as a timeline. */
export const LogReader = ({ projectId, run, open, onOpen, surface }: Readonly<{ projectId: string; run: RunDetail; open: LogRecord | null; onOpen: (record: LogRecord | null) => void; surface?: ReaderSurface }>) => {
  const { t } = useTranslation(NAMESPACES.runs);
  const entries = useMemo<readonly RecordEntry[]>(
    () => [
      ...(run.snags === null ? [] : [{ key: LOG_RECORDS.snags, title: t("sections.snags"), filePath: run.snags.path, render: () => <Snags run={run} /> }]),
      ...(run.shiftLog === null ? [] : [{ key: LOG_RECORDS.shiftLog, title: t("sections.log"), filePath: run.shiftLog.path, render: () => <ShiftLogView lines={run.shiftLog?.lines ?? []} /> }]),
    ],
    [run, t],
  );
  return <RecordReader projectId={projectId} entries={entries} openKey={open} onOpen={(key) => { onOpen(key === null ? null : (key as LogRecord)); }} surface={surface} />;
};

const FINDING_ICONS: Readonly<Record<FindingKind, ReactNode>> = {
  [FINDING_KINDS.failed]: <IconCircleX size={16} color="var(--mantine-color-red-6)" />,
  [FINDING_KINDS.needsDecision]: <IconGavel size={16} color="var(--mantine-color-blue-6)" />,
  [FINDING_KINDS.unverified]: <IconAlertTriangle size={16} color="var(--mantine-color-yellow-7)" />,
  [FINDING_KINDS.finished]: <IconCircleCheck size={16} color="var(--mantine-color-teal-6)" />,
};

/** The groups of the summary, in the order a person needs them. */
const FINDING_ORDER: readonly FindingKind[] = [FINDING_KINDS.failed, FINDING_KINDS.needsDecision, FINDING_KINDS.unverified, FINDING_KINDS.finished];

interface ReviewProps {
  readonly run: RunDetail;
  readonly onOpenReceipt: (receiptId: string) => void;
  /** Opens a decision the summary names; a decision the page cannot open shows as text. */
  readonly onOpenDecision?: ((decisionId: string) => void) | undefined;
}

/** What clicking a finding opens: its decision where the page can open one, else its receipt; null when it names neither. */
const openerOf = ({ finding, onOpenReceipt, onOpenDecision }: Readonly<Omit<ReviewProps, "run"> & { finding: RunFinding }>): (() => void) | null => {
  const { decisionId, receiptId } = finding;
  if (decisionId !== null && onOpenDecision !== undefined) return () => { onOpenDecision(decisionId); };
  return receiptId === null ? null : () => { onOpenReceipt(receiptId); };
};

/** One line of the summary, as a link to its record when it has one the page can open. */
const FindingLine = ({ run, finding, onOpenReceipt, onOpenDecision }: Readonly<ReviewProps & { finding: RunFinding }>) => {
  const item = run.items.find((candidate) => candidate.id === finding.itemId);
  const label = finding.decisionId === null && item !== undefined ? `${String(item.number)}. ${finding.title}` : finding.title;
  const open = openerOf({ finding, onOpenReceipt, onOpenDecision });
  return (
    <Stack gap={0} data-testid="run-finding" data-kind={finding.kind} data-record={finding.decisionId ?? finding.receiptId ?? ""}>
      {open === null ? (
        <Text size="sm" style={{ overflowWrap: "anywhere" }}>
          {label}
        </Text>
      ) : (
        <Button variant="subtle" size="compact-sm" justify="flex-start" onClick={open} styles={{ label: { whiteSpace: "normal", textAlign: "start" } }} h="auto" py={2}>
          {label}
        </Button>
      )}
      {finding.note !== null && (
        <Text size="xs" c="dimmed" ps="xs" style={{ overflowWrap: "anywhere" }}>
          {finding.note}
        </Text>
      )}
    </Stack>
  );
};

/** How the run's finished items stand with the person: comments still open, and how many were reviewed, sent back or wait. */
const ReviewCounts = ({ run }: Readonly<{ run: RunDetail }>) => {
  const { t } = useTranslation(NAMESPACES.runs);
  // Only a finished item is reviewed; one still open waits for the shift, not for the person.
  const finished = new Set(run.items.filter((item) => item.state === ITEM_STATES.ticked).map((item) => item.id));
  const of = run.reviews.filter((review) => finished.has(review.itemId));
  if (of.length === 0) return null;
  const count = (standing: string) => of.filter((review) => review.standing === standing).length;
  const open = run.reviews.reduce((sum, review) => sum + review.open, 0);
  return (
    <Group gap="xs" mb="sm" data-testid="review-counts">
      {open > 0 && (
        <Badge variant="outline" color="orange" data-count="open">
          {t("itemReview.counts.open", { count: open })}
        </Badge>
      )}
      <Badge variant="light" color="teal" data-count="reviewed">
        {t("itemReview.counts.reviewed", { count: count(REVIEW_STANDINGS.reviewed) })}
      </Badge>
      <Badge variant="light" color="orange" data-count="sent-back">
        {t("itemReview.counts.sentBack", { count: count(REVIEW_STANDINGS.sentBack) })}
      </Badge>
      <Badge variant="light" color="gray" data-count="waiting">
        {t("itemReview.counts.waiting", { count: count(REVIEW_STANDINGS.waiting) })}
      </Badge>
    </Group>
  );
};

/**
 * The run's summary: what failed, what waits for a decision, what no check covered and what
 * finished, each linked to its record, and the receipts to read first. While the shift runs it is
 * its progress; once it has ended it is the morning review.
 */
export const RunReviewCard = ({ run, onOpenReceipt, onOpenDecision }: Readonly<ReviewProps>) => {
  const { t } = useTranslation(NAMESPACES.runs);
  const running = run.place === RUN_PLACES.live && run.state === RUN_STATES.armed;
  const groups = FINDING_ORDER.map((kind) => [kind, run.review.findings.filter((finding) => finding.kind === kind)] as const);
  const first = run.review.first.map((id) => run.receipts.find((receipt) => receipt.id === id)).filter((receipt) => receipt !== undefined);
  return (
    <Section title={t(running ? "review.progress" : "review.morning")}>
      <div data-testid="run-review" data-mode={running ? "progress" : "morning"}>
        <ReviewCounts run={run} />
        <SimpleGrid cols={{ base: 1, md: 2 }} spacing="lg">
          <Stack gap="xs" data-testid="review-first">
            <Group gap={6}>
              <IconListNumbers size={16} />
              <Text size="sm" fw={600}>
                {t("review.first")}
              </Text>
              <Badge variant="light" color="gray">
                {t(run.review.recordedOrder ? "review.recordedOrder" : "review.suggestedOrder")}
              </Badge>
            </Group>
            {first.length === 0 ? (
              <Text size="sm" c="dimmed">
                {t("review.nothingYet")}
              </Text>
            ) : (
              <List type="ordered" size="sm" spacing={2}>
                {first.map((receipt) => (
                  <List.Item key={receipt.id} data-testid="review-step">
                    <Button variant="subtle" size="compact-sm" justify="flex-start" onClick={() => { onOpenReceipt(receipt.id); }} styles={{ label: { whiteSpace: "normal", textAlign: "start" } }} h="auto" py={2}>
                      {receiptLabel(run, receipt)}
                    </Button>
                  </List.Item>
                ))}
              </List>
            )}
          </Stack>
          <Stack gap="md">
            {groups.map(([kind, findings]) => (
              <Stack key={kind} gap={4} data-testid="review-group" data-kind={kind}>
                <Group gap={6}>
                  {FINDING_ICONS[kind]}
                  <Text size="sm" fw={600}>
                    {t(`review.kinds.${kind}`)}
                  </Text>
                  <Badge variant="light" color="gray">
                    {findings.length}
                  </Badge>
                </Group>
                {findings.map((finding, index) => (
                  <FindingLine key={`${finding.itemId ?? ""}-${finding.decisionId ?? ""}-${String(index)}`} run={run} finding={finding} onOpenReceipt={onOpenReceipt} onOpenDecision={onOpenDecision} />
                ))}
              </Stack>
            ))}
          </Stack>
        </SimpleGrid>
      </div>
    </Section>
  );
};
