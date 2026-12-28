import type { EvidenceLink, ReceiptLink, ShiftDetail } from "@contracts/shifts";
import { EVIDENCE_KINDS, RECEIPT_KINDS } from "@contracts/shifts";
import { fileNameOf } from "@core/path-names";
import { MARKDOWN_FILE } from "@shared/records/paths";
import { type EvidenceFile, formOf } from "@shared/records/receipt-parts";

/**
 * A shift's receipts in the order a person reads them: each item's receipt in item order, then
 * receipts that belong to no item, then the morning pages and the shift's other pages.
 */
export const receiptOrder = (shift: ShiftDetail): readonly ReceiptLink[] => {
  const place = new Map(shift.items.map((item, index) => [item.id, index]));
  const rank = (receipt: ReceiptLink): number => {
    if (receipt.kind === RECEIPT_KINDS.morning) return shift.items.length + 1;
    if (receipt.kind === RECEIPT_KINDS.page) return shift.items.length + 2;
    return receipt.itemId === null ? shift.items.length : (place.get(receipt.itemId) ?? shift.items.length);
  };
  return shift.receipts.toSorted((left, right) => rank(left) - rank(right) || left.id.localeCompare(right.id));
};

/** One file of a shift's evidence. */
export interface EvidenceItem {
  readonly id: string;
  /** What it is called where it is kept: its place in its receipt's folder, or a finding's own id. */
  readonly name: string;
  /** Its path in the project. */
  readonly path: string;
  /** Its path in the shift's receipts folder; null when it is kept elsewhere. */
  readonly inReceipts: string | null;
}

/** The evidence kept for one receipt, or the shift's evidence that belongs to none. */
export interface EvidenceGroup {
  readonly key: string;
  readonly receipt: ReceiptLink | null;
  readonly files: readonly EvidenceItem[];
}

const nameElsewhere = (file: EvidenceLink): string => (file.kind === EVIDENCE_KINDS.finding ? file.id : fileNameOf(file.path));

/** The shift's evidence by the receipt whose folder holds it, in the receipts' reading order; what belongs to no receipt comes last. */
export const evidenceGroups = (shift: ShiftDetail): readonly EvidenceGroup[] => {
  const left = new Set(shift.evidence);
  const groups: EvidenceGroup[] = [];
  for (const receipt of receiptOrder(shift)) {
    const folder = `${receipt.path.replace(MARKDOWN_FILE, "")}/`;
    const files = shift.evidence.filter((file) => file.path.startsWith(folder));
    if (files.length === 0) continue;
    for (const file of files) left.delete(file);
    const receipts = folder.length - fileNameOf(folder.slice(0, -1)).length - 1;
    groups.push({
      key: receipt.id,
      receipt,
      files: files.map((file) => ({ id: file.id, name: file.path.slice(folder.length), path: file.path, inReceipts: file.path.slice(receipts) })),
    });
  }
  if (left.size > 0) groups.push({ key: "", receipt: null, files: [...left].map((file) => ({ id: file.id, name: nameElsewhere(file), path: file.path, inReceipts: null })) });
  return groups;
};

/** The files of a group that are in the receipts folder, as a receipt shows its own. */
export const filesOf = (group: EvidenceGroup): readonly EvidenceFile[] =>
  group.files.flatMap(({ name, inReceipts }) => (inReceipts === null ? [] : [{ form: formOf(inReceipts), label: name, path: inReceipts }]));
