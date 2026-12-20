import type { EvidenceLink, ReceiptLink, ShiftDetail } from "@contracts/shifts";
import { RECEIPT_KINDS } from "@contracts/shifts";
import { NAMESPACES } from "@core/constants";
import { Paper, Stack, Text } from "@mantine/core";
import type { BlockContext } from "@shared/markdown/Blocks";
import { Blocks } from "@shared/markdown/Blocks";
import { parseBlocks } from "@shared/markdown/parse";
import { useReceipt } from "@shared/records/api";
import { linkedPath, MARKDOWN_FILE, recordFileUrl, recordLinks } from "@shared/records/paths";
import { ReceiptView } from "@shared/records/ReceiptView";
import type { RecordEntry } from "@shared/records/RecordReader";
import { RecordReader } from "@shared/records/RecordReader";
import { ShiftLogView } from "@shared/records/ShiftLogView";
import { SummaryCards } from "@shared/records/SummaryCards";
import { withKeys } from "@shared/ui/keys";
import { QueryState } from "@shared/ui/QueryState";
import { useMemo } from "react";
import { useTranslation } from "react-i18next";

/**
 * A run's receipts in the order a person reads them: each item's receipt in item order, then
 * receipts that belong to no item, then the morning pages and the shift's other pages.
 */
export const receiptOrder = (run: ShiftDetail): readonly ReceiptLink[] => {
  const place = new Map(run.items.map((item, index) => [item.id, index]));
  const rank = (receipt: ReceiptLink): number => {
    if (receipt.kind === RECEIPT_KINDS.morning) return run.items.length + 1;
    if (receipt.kind === RECEIPT_KINDS.page) return run.items.length + 2;
    return receipt.itemId === null ? run.items.length : (place.get(receipt.itemId) ?? run.items.length);
  };
  return run.receipts.toSorted((left, right) => rank(left) - rank(right) || left.id.localeCompare(right.id));
};

/** What a receipt is called in a list: its item's number and title, else its own name. */
export const receiptLabel = (run: ShiftDetail, receipt: ReceiptLink): string => {
  const item = run.items.find((candidate) => candidate.id === receipt.itemId);
  return item === undefined ? receipt.id : `${String(item.number)}. ${item.title}`;
};

/** A receipt's evidence: the files in the folder named after it, which may have no receipt of its own. */
export interface EvidenceGroup {
  readonly folder: string;
  readonly receipt: ReceiptLink | null;
  readonly files: readonly EvidenceLink[];
}

/** The run's evidence by the receipt whose folder holds it, in the receipts' order; other folders after. */
export const evidenceGroups = (run: ShiftDetail): readonly EvidenceGroup[] => {
  const byFolder = new Map<string, EvidenceLink[]>();
  for (const file of run.evidence) {
    const folder = file.path.slice(0, Math.max(file.path.lastIndexOf("/"), 0));
    byFolder.set(folder, [...(byFolder.get(folder) ?? []), file]);
  }
  const ordered = receiptOrder(run);
  const receiptOf = (folder: string) => ordered.find((receipt) => receipt.path === `${folder}.md`) ?? null;
  const rank = (group: EvidenceGroup) => (group.receipt === null ? ordered.length : ordered.indexOf(group.receipt));
  return [...byFolder.entries()].map(([folder, files]) => ({ folder, receipt: receiptOf(folder), files })).toSorted((a, b) => rank(a) - rank(b));
};

/** One file of the run's receipts folder, read and laid out for what it is. */
const ReceiptRecord = ({ projectId, run, receiptId, onOpen }: Readonly<{ projectId: string; run: ShiftDetail; receiptId: string; onOpen: (receiptId: string) => void }>) => {
  const receipt = useReceipt(projectId, run.id, receiptId);
  const data = receipt.data;
  const folder = data === undefined ? "" : data.path.slice(0, Math.max(data.path.lastIndexOf("/"), 0));
  const pageContext = useMemo<BlockContext>(
    () => ({
      softBreaks: true,
      link: (href) => {
        const path = href.replace(/^\.\//, "");
        if (!MARKDOWN_FILE.test(path)) return null;
        const sibling = path.replace(MARKDOWN_FILE, "");
        if (run.receipts.some((entry) => entry.id === sibling)) return { onClick: () => { onOpen(sibling); } };
        const named = linkedPath(`${folder}/`, path);
        return named === null ? null : { href: recordFileUrl(projectId, named) };
      },
    }),
    [run.receipts, projectId, folder, onOpen],
  );
  return (
    <QueryState isPending={receipt.isPending} error={receipt.error} hasData={data !== undefined} onRetry={() => void receipt.refetch()}>
      {data !== undefined &&
        (data.kind === RECEIPT_KINDS.receipt ? (
          <ReceiptView projectId={projectId} shiftId={run.id} receipt={data} run={run} onOpenReceipt={onOpen} />
        ) : (
          <SummaryCards markdown={data.markdown} context={pageContext} />
        ))}
    </QueryState>
  );
};

/** The run's receipts, one open at a time, filling the screen, in reading order. */
export const ReceiptReader = ({ projectId, run, receiptId, onOpen }: Readonly<{ projectId: string; run: ShiftDetail; receiptId: string | null; onOpen: (receiptId: string | null) => void }>) => {
  const entries = useMemo<readonly RecordEntry[]>(
    () =>
      receiptOrder(run).map((receipt) => ({
        key: receipt.id,
        title: receiptLabel(run, receipt),
        filePath: receipt.path,
        render: () => <ReceiptRecord projectId={projectId} run={run} receiptId={receipt.id} onOpen={onOpen} />,
      })),
    [run, projectId, onOpen],
  );
  return <RecordReader projectId={projectId} entries={entries} openKey={receiptId} onOpen={onOpen} />;
};

/** The run's logs a reader opens: its snag log and its shift log. */
export const LOG_RECORDS = { snags: "snags", shiftLog: "shift-log" } as const;
export type LogRecord = (typeof LOG_RECORDS)[keyof typeof LOG_RECORDS];

/** The snags a run logged, each on its own card. */
export const Snags = ({ projectId, run }: Readonly<{ projectId: string; run: ShiftDetail }>) => {
  const { t } = useTranslation(NAMESPACES.runs);
  const entries = run.snags?.entries ?? [];
  const path = run.snags?.path ?? null;
  const links = useMemo(() => recordLinks(projectId, path), [projectId, path]);
  if (entries.length === 0) return <Text c="dimmed">{t("none")}</Text>;
  return (
    <Stack gap="xs" data-testid="run-snags">
      {withKeys(entries, (entry) => entry.text).map(({ key, item: entry }) => (
        <Paper key={key} withBorder radius="md" p="sm" data-testid="snag-card">
          <Blocks blocks={parseBlocks(entry.text)} context={links} />
        </Paper>
      ))}
    </Stack>
  );
};

/** The run's snag log and shift log, one open at a time, the shift log as a timeline. */
export const LogReader = ({ projectId, run, open, onOpen }: Readonly<{ projectId: string; run: ShiftDetail; open: LogRecord | null; onOpen: (record: LogRecord | null) => void }>) => {
  const { t } = useTranslation(NAMESPACES.runs);
  const entries = useMemo<readonly RecordEntry[]>(
    () => [
      ...(run.snags === null ? [] : [{ key: LOG_RECORDS.snags, title: t("sections.snags"), filePath: run.snags.path, render: () => <Snags projectId={projectId} run={run} /> }]),
      ...(run.shiftLog === null ? [] : [{ key: LOG_RECORDS.shiftLog, title: t("sections.log"), filePath: run.shiftLog.path, render: () => <ShiftLogView lines={run.shiftLog?.lines ?? []} /> }]),
    ],
    [run, t],
  );
  return <RecordReader projectId={projectId} entries={entries} openKey={open} onOpen={(key) => { onOpen(key === null ? null : (key as LogRecord)); }} />;
};
