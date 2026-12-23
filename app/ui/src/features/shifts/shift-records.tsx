import type { EvidenceLink, ReceiptLink, ShiftDetail } from "@contracts/shifts";
import { DESTINATION_KINDS } from "@contracts/delegation";
import { RECEIPT_KINDS } from "@contracts/shifts";
import { NAMESPACES } from "@core/constants";
import { Button, Paper, SimpleGrid, Stack, Text } from "@mantine/core";
import { GUIDE_TARGET_ATTRIBUTE, guideTarget } from "@shared/delegation/guidance";
import type { BlockContext } from "@shared/markdown/Blocks";
import { Blocks } from "@shared/markdown/Blocks";
import { InlineText } from "@shared/markdown/InlineText";
import { parseBlocks } from "@shared/markdown/parse";
import { useReceipt } from "@shared/records/api";
import { linkedPath, MARKDOWN_FILE, recordFileUrl, recordLinks } from "@shared/records/paths";
import { ReceiptView } from "@shared/records/ReceiptView";
import type { RecordEntry } from "@shared/records/RecordReader";
import { RecordReader } from "@shared/records/RecordReader";
import { ShiftLogView } from "@shared/records/ShiftLogView";
import { SummaryCards } from "@shared/records/SummaryCards";
import { withKeys } from "@shared/ui/keys";
import { PathText } from "@shared/ui/PathText";
import { QueryState } from "@shared/ui/QueryState";
import { Section } from "@shared/ui/Section";
import { useCallback, useMemo } from "react";
import { useTranslation } from "react-i18next";

/**
 * A shift's receipts in the order a person reads them: each item's receipt in item order, then
 * receipts that belong to no item, then the morning pages and the shift's other pages.
 */
const receiptOrder = (shift: ShiftDetail): readonly ReceiptLink[] => {
  const place = new Map(shift.items.map((item, index) => [item.id, index]));
  const rank = (receipt: ReceiptLink): number => {
    if (receipt.kind === RECEIPT_KINDS.morning) return shift.items.length + 1;
    if (receipt.kind === RECEIPT_KINDS.page) return shift.items.length + 2;
    return receipt.itemId === null ? shift.items.length : (place.get(receipt.itemId) ?? shift.items.length);
  };
  return shift.receipts.toSorted((left, right) => rank(left) - rank(right) || left.id.localeCompare(right.id));
};

/** The pages the product itself keeps beside the receipts, each with a name of its own in the words files. */
const OWN_PAGES = ["architecture", "previous-report", "shift-map"] as const;

/** What a receipt is called in a list: its item's number and title, the morning report and the shift's own pages by their names, else its own name. */
export const useReceiptLabel = (shift: ShiftDetail): ((receipt: ReceiptLink) => string) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  return useCallback(
    (receipt) => {
      if (receipt.kind === RECEIPT_KINDS.morning) return t("receipt.morning");
      const item = shift.items.find((candidate) => candidate.id === receipt.itemId);
      if (item !== undefined) return `${String(item.number)}. ${item.title}`;
      const own = OWN_PAGES.find((page) => page === receipt.id);
      return own === undefined ? receipt.id : t(`receipt.pages.${own}`);
    },
    [shift.items, t],
  );
};

/** A receipt's evidence: the files in the folder named after it, which may have no receipt of its own. */
export interface EvidenceGroup {
  readonly folder: string;
  readonly receipt: ReceiptLink | null;
  readonly files: readonly EvidenceLink[];
}

/** The shift's evidence by the receipt whose folder holds it, in the receipts' order; other folders after. */
export const evidenceGroups = (shift: ShiftDetail): readonly EvidenceGroup[] => {
  const byFolder = new Map<string, EvidenceLink[]>();
  for (const file of shift.evidence) {
    const folder = file.path.slice(0, Math.max(file.path.lastIndexOf("/"), 0));
    byFolder.set(folder, [...(byFolder.get(folder) ?? []), file]);
  }
  const ordered = receiptOrder(shift);
  const receiptOf = (folder: string) => ordered.find((receipt) => receipt.path === `${folder}.md`) ?? null;
  const rank = (group: EvidenceGroup) => (group.receipt === null ? ordered.length : ordered.indexOf(group.receipt));
  return [...byFolder.entries()].map(([folder, files]) => ({ folder, receipt: receiptOf(folder), files })).toSorted((a, b) => rank(a) - rank(b));
};

/** A button that shows its whole title, on as many lines as it takes. */
const WHOLE_TITLE = {
  root: { height: "auto", minHeight: "var(--button-height)", paddingBlock: 4 },
  label: { whiteSpace: "normal", overflowWrap: "anywhere", textAlign: "start", lineHeight: 1.4 },
} as const;

/** The shift's receipts in reading order, each opening in full view, beside the evidence kept for them; a shift with no evidence gives them the whole width. */
export const ReceiptList = ({ shift, onOpen }: Readonly<{ shift: ShiftDetail; onOpen: (receiptId: string) => void }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const labelOf = useReceiptLabel(shift);
  const link = (receipt: ReceiptLink) => (
    <Button variant="subtle" size="xs" justify="flex-start" styles={WHOLE_TITLE} onClick={() => { onOpen(receipt.id); }}>
      <InlineText text={labelOf(receipt)} />
    </Button>
  );
  return (
    <SimpleGrid cols={{ base: 1, md: shift.evidence.length === 0 ? 1 : 2 }} spacing="md">
      <Section title={t("sections.receipts")}>
        {shift.receipts.length === 0 && <Text c="dimmed">{t("none")}</Text>}
        {receiptOrder(shift).map((receipt) => (
          <Stack key={receipt.id} gap={0} data-testid="receipt-row" {...{ [GUIDE_TARGET_ATTRIBUTE]: guideTarget(DESTINATION_KINDS.receipt, receipt.id) }}>
            {link(receipt)}
          </Stack>
        ))}
      </Section>
      {shift.evidence.length > 0 && (
        <Section title={t("sections.evidence")}>
          <Stack gap="sm">
            {evidenceGroups(shift).map((group) => (
              <Stack key={group.folder} gap={2} data-testid="evidence-group">
                {group.receipt === null ? <PathText path={group.folder} size="xs" fw={600} /> : link(group.receipt)}
                {group.files.map((file) => (
                  <PathText key={file.id} {...{ [GUIDE_TARGET_ATTRIBUTE]: guideTarget(DESTINATION_KINDS.evidence, file.id) }} path={file.path.slice(group.folder.length + 1)} size="xs" c="dimmed" ps="sm" />
                ))}
              </Stack>
            ))}
          </Stack>
        </Section>
      )}
    </SimpleGrid>
  );
};

/** One file of the shift's receipts folder, read and laid out for what it is. */
const ReceiptRecord = ({ projectId, shift, receiptId, onOpen }: Readonly<{ projectId: string; shift: ShiftDetail; receiptId: string; onOpen: (receiptId: string) => void }>) => {
  const receipt = useReceipt(projectId, shift.id, receiptId);
  const data = receipt.data;
  const folder = data === undefined ? "" : data.path.slice(0, Math.max(data.path.lastIndexOf("/"), 0));
  const pageContext = useMemo<BlockContext>(
    () => ({
      softBreaks: true,
      link: (href) => {
        const path = href.replace(/^\.\//, "");
        if (!MARKDOWN_FILE.test(path)) return null;
        const sibling = path.replace(MARKDOWN_FILE, "");
        if (shift.receipts.some((entry) => entry.id === sibling)) return { onClick: () => { onOpen(sibling); } };
        const named = linkedPath(`${folder}/`, path);
        return named === null ? null : { href: recordFileUrl(projectId, named) };
      },
    }),
    [shift.receipts, projectId, folder, onOpen],
  );
  return (
    <QueryState isPending={receipt.isPending} error={receipt.error} hasData={data !== undefined} onRetry={() => void receipt.refetch()}>
      {data !== undefined &&
        (data.kind === RECEIPT_KINDS.receipt ? (
          <ReceiptView projectId={projectId} shiftId={shift.id} receipt={data} shift={shift} onOpenReceipt={onOpen} />
        ) : (
          <SummaryCards markdown={data.markdown} context={pageContext} />
        ))}
    </QueryState>
  );
};

/** The shift's receipts, one open at a time, filling the screen, in reading order. */
export const ReceiptReader = ({ projectId, shift, receiptId, onOpen }: Readonly<{ projectId: string; shift: ShiftDetail; receiptId: string | null; onOpen: (receiptId: string | null) => void }>) => {
  const labelOf = useReceiptLabel(shift);
  const entries = useMemo<readonly RecordEntry[]>(
    () =>
      receiptOrder(shift).map((receipt) => ({
        key: receipt.id,
        title: labelOf(receipt),
        filePath: receipt.path,
        render: () => <ReceiptRecord projectId={projectId} shift={shift} receiptId={receipt.id} onOpen={onOpen} />,
      })),
    [shift, projectId, onOpen, labelOf],
  );
  return <RecordReader projectId={projectId} entries={entries} openKey={receiptId} onOpen={onOpen} />;
};

/** The shift's logs a reader opens: its snag log and its shift log. */
export const LOG_RECORDS = { snags: "snags", shiftLog: "shift-log" } as const;
export type LogRecord = (typeof LOG_RECORDS)[keyof typeof LOG_RECORDS];

/** The snags a shift logged, each on its own card. */
export const Snags = ({ projectId, shift }: Readonly<{ projectId: string; shift: ShiftDetail }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const entries = shift.snags?.entries ?? [];
  const path = shift.snags?.path ?? null;
  const links = useMemo(() => recordLinks(projectId, path), [projectId, path]);
  if (entries.length === 0) return <Text c="dimmed">{t("none")}</Text>;
  return (
    <Stack gap="xs" data-testid="shift-snags">
      {withKeys(entries, (entry) => entry.text).map(({ key, item: entry }) => (
        <Paper key={key} withBorder radius="md" p="sm" data-testid="snag-card">
          <Blocks blocks={parseBlocks(entry.text)} context={links} />
        </Paper>
      ))}
    </Stack>
  );
};

/** The shift's snag log and shift log, one open at a time, the shift log as a timeline. */
export const LogReader = ({ projectId, shift, open, onOpen }: Readonly<{ projectId: string; shift: ShiftDetail; open: LogRecord | null; onOpen: (record: LogRecord | null) => void }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const entries = useMemo<readonly RecordEntry[]>(
    () => [
      ...(shift.snags === null ? [] : [{ key: LOG_RECORDS.snags, title: t("sections.snags"), filePath: shift.snags.path, render: () => <Snags projectId={projectId} shift={shift} /> }]),
      ...(shift.shiftLog === null ? [] : [{ key: LOG_RECORDS.shiftLog, title: t("sections.log"), filePath: shift.shiftLog.path, render: () => <ShiftLogView lines={shift.shiftLog?.lines ?? []} /> }]),
    ],
    [shift, t],
  );
  return <RecordReader projectId={projectId} entries={entries} openKey={open} onOpen={(key) => { onOpen(key === null ? null : (key as LogRecord)); }} />;
};
