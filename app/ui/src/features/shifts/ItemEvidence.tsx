import type { ShiftDetail, ShiftItem } from "@contracts/shifts";
import { ITEM_SECTIONS, ITEM_STATES } from "@contracts/shifts";
import { NAMESPACES } from "@core/constants";
import { Alert, Stack } from "@mantine/core";
import { parseBlocks } from "@shared/markdown/parse";
import type { BlockContext } from "@shared/markdown/Blocks";
import { ReceiptEvidence } from "@shared/records/ReceiptEvidence";
import { type EvidenceFile, evidenceSection, formOf, type ReceiptParts, saysNone } from "@shared/records/receipt-parts";
import { StateView } from "@shared/ui/StateView";
import { IconAlertTriangle, IconPaperclip } from "@tabler/icons-react";
import { useTranslation } from "react-i18next";
import { evidenceGroups } from "./shift-evidence";

/** What an item has of evidence: the files kept for it, whether there is any at all, and whether its list asked for some that is not there. */
export interface EvidenceOfItem {
  readonly files: readonly EvidenceFile[];
  readonly has: boolean;
  readonly asked: boolean;
  /** It was asked for, the item is over, and there is none; or the shift's own check found some missing. */
  readonly missing: boolean;
}

const nameOf = (item: ShiftItem): string => `${String(item.number)}. ${item.title}`;

/** Reads an item's evidence from the shift's files and, once it is read, its receipt. */
export const evidenceOfItem = (shift: ShiftDetail, item: ShiftItem, parts: ReceiptParts | undefined): EvidenceOfItem => {
  const files = evidenceGroups(shift)
    .filter(({ receipt }) => receipt?.itemId === item.id)
    .flatMap((group) => group.files.flatMap(({ name, inReceipts }) => (inReceipts === null ? [] : [{ form: formOf(inReceipts), label: name, path: inReceipts }])));
  const lacking = shift.evidenceMissing?.includes(nameOf(item)) === true;
  const asked = lacking || (item.sections ?? []).some(({ part, text }) => part === ITEM_SECTIONS.evidence && !saysNone(parseBlocks(text)));
  const has = files.length > 0 || (parts !== undefined && evidenceSection(parts.sections) !== undefined);
  // Until its receipt is read, nothing is known to be missing from it.
  const read = parts !== undefined || item.receiptId === null;
  return { files, has, asked, missing: lacking || (asked && !has && read && item.state === ITEM_STATES.ticked) };
};

/** All the evidence of one item: what its receipt shows of it, and every other file kept for it; or why there is none. */
export const ItemEvidence = ({ projectId, shift, item, evidence, parts, context }: Readonly<{ projectId: string; shift: ShiftDetail; item: ShiftItem; evidence: EvidenceOfItem; parts: ReceiptParts | undefined; context: BlockContext }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const kept = new Set(evidence.files.map((file) => file.path));
  return (
    <Stack gap="md" data-testid="item-evidence">
      {evidence.missing && (
        <Alert color="orange" variant="light" icon={<IconAlertTriangle size={18} />}>
          {t(evidence.has ? "itemWindow.evidence.lacking" : "itemWindow.evidence.missing")}
        </Alert>
      )}
      {evidence.has && item.receiptId !== null && (
        <ReceiptEvidence blocks={(parts && evidenceSection(parts.sections)?.blocks) ?? []} kept={evidence.files} context={context} projectId={projectId} shiftId={shift.id} receiptId={item.receiptId} item={nameOf(item)} hasFile={(path) => kept.has(path)} />
      )}
      {!evidence.has && !evidence.missing && <StateView state={{ kind: "empty", icon: IconPaperclip, message: t(evidence.asked ? "itemWindow.evidence.notYet" : "itemWindow.evidence.notAsked") }} />}
    </Stack>
  );
};
