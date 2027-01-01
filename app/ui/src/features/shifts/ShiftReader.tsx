import type { ShiftItem } from "@contracts/shifts";
import { useReceiptLabel } from "@shared/records/receipt-label";
import { type RecordEntry, RecordReader } from "@shared/records/RecordReader";
import { useMemo } from "react";
import { ITEM_TABS, type ItemTab } from "./item-records";
import { ItemTabs, ItemWindow, type ItemWindowProps } from "./ItemWindow";
import { receiptOrder } from "./shift-evidence";
import { ReceiptRecord } from "./shift-records";

/** What a shift's reader can hold open: an item at one of its tabs, or a page of the shift that is no item's, such as its morning page. */
export const OPEN_KINDS = { item: "item", page: "page" } as const;
export type OpenRecord = { readonly kind: typeof OPEN_KINDS.item; readonly id: string; readonly tab: ItemTab; /** The section its plan opens at; left out for the first. */ readonly section?: string | undefined } | { readonly kind: typeof OPEN_KINDS.page; readonly id: string };

/** What a receipt opens: its item's window on the receipt, or the page it is. */
export const openedByReceipt = ({ items, receipts }: ItemWindowProps["shift"], receiptId: string): OpenRecord => {
  const itemId = receipts.find((receipt) => receipt.id === receiptId)?.itemId;
  const item = items.find((candidate) => candidate.id === itemId);
  return item?.receiptId === receiptId ? { kind: OPEN_KINDS.item, id: item.id, tab: ITEM_TABS.receipt } : { kind: OPEN_KINDS.page, id: receiptId };
};

/** One item of the shift with everything recorded of it, filling the screen; the arrows go to the item before and after it and keep the tab. The shift's other pages open the same way, among themselves. */
export const ShiftReader = ({ open, onOpen, ...from }: ItemWindowProps & Readonly<{ open: OpenRecord | null; onOpen: (open: OpenRecord | null) => void }>) => {
  const labelOf = useReceiptLabel();
  const { projectId, shift, onOpenReceipt } = from;
  const pages = useMemo(() => receiptOrder(shift).filter((receipt) => openedByReceipt(shift, receipt.id).kind === OPEN_KINDS.page), [shift]);
  if (open?.kind === OPEN_KINDS.page) {
    const entries = pages.map((page): RecordEntry => ({
      key: page.id,
      title: labelOf(shift, page),
      filePath: page.path,
      render: () => <ReceiptRecord projectId={projectId} shift={shift} receiptId={page.id} onOpen={onOpenReceipt} />,
    }));
    return <RecordReader projectId={projectId} entries={entries} openKey={open.id} onOpen={(id) => { onOpen(id === null ? null : { ...open, id }); }} />;
  }
  const tab = open?.tab ?? ITEM_TABS.plan;
  const item = shift.items.find((candidate) => candidate.id === open?.id);
  /** The file the open tab is drawn from: the item's own, the shift's log of findings, or the item's receipt; none for a tab drawn from several. */
  const fileOf = ({ path, receiptId }: ShiftItem): string | null => {
    if (tab === ITEM_TABS.findings) return shift.snags?.path ?? null;
    if (tab === ITEM_TABS.plan) return path ?? shift.punchList ?? null;
    return tab === ITEM_TABS.decisions || tab === ITEM_TABS.review ? null : (shift.receipts.find((receipt) => receipt.id === receiptId)?.path ?? null);
  };
  const entries = shift.items.map((each): RecordEntry => ({
    key: each.id,
    title: `${String(each.number)}. ${each.title}`,
    filePath: fileOf(each),
    render: () => <ItemWindow {...from} item={each} tab={tab} section={open?.kind === OPEN_KINDS.item && open.id === each.id ? open.section : undefined} />,
  }));
  return (
    <RecordReader
      projectId={projectId}
      entries={entries}
      openKey={open?.id ?? null}
      onOpen={(id) => { onOpen(id === null ? null : { kind: OPEN_KINDS.item, id, tab }); }}
      tabs={item !== undefined && <ItemTabs {...from} item={item} tab={tab} onTab={(next) => { onOpen({ kind: OPEN_KINDS.item, id: item.id, tab: next }); }} />}
      wide
    />
  );
};
