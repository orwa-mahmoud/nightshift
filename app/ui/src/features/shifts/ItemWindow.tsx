import type { ShiftDetail, ShiftItem } from "@contracts/shifts";
import type { TimelineResponse } from "@contracts/timeline";
import { NAMESPACES } from "@core/constants";
import { folderOf } from "@core/path-names";
import { Stack, Text } from "@mantine/core";
import type { ProjectDecision } from "@shared/decisions/answer";
import type { OpensDecision } from "@shared/decisions/DecisionCard";
import { Blocks } from "@shared/markdown/Blocks";
import { useReceipt } from "@shared/records/api";
import { GateChecks } from "@shared/records/GateChecks";
import { receiptContext } from "@shared/records/receipt-context";
import { receiptParts } from "@shared/records/receipt-parts";
import { hasUsage, ReceiptUsage } from "@shared/records/ReceiptUsage";
import { ReceiptView } from "@shared/records/ReceiptView";
import { RecordPart } from "@shared/records/RecordPart";
import { type RecordTab, RecordTabs } from "@shared/records/RecordTabs";
import { RecordedCommands } from "@shared/records/WhatRan";
import { QueryState } from "@shared/ui/QueryState";
import { StateView } from "@shared/ui/StateView";
import { IconBug, IconChartBar, IconEyeCheck, IconGavel, IconListDetails, IconPaperclip, IconReceipt, IconTerminal2 } from "@tabler/icons-react";
import { type ComponentType, type ReactNode, useMemo } from "react";
import { useTranslation } from "react-i18next";
import { evidenceOfItem, ItemEvidence } from "./ItemEvidence";
import { ITEM_TABS, itemsNamed, type ItemTab } from "./item-records";
import { ItemReviews, reviewsOfItem } from "./ItemReviews";
import { ItemView } from "./ItemView";
import classes from "./item-window.module.css";
import { ShiftDecisionCards, type ShiftDecisions } from "./shift-decisions";
import { ShiftFindings } from "./shift-findings";

const TAB_ICONS: Readonly<Record<ItemTab, ReactNode>> = {
  [ITEM_TABS.plan]: <IconListDetails size={16} />,
  [ITEM_TABS.receipt]: <IconReceipt size={16} />,
  [ITEM_TABS.evidence]: <IconPaperclip size={16} />,
  [ITEM_TABS.review]: <IconEyeCheck size={16} />,
  [ITEM_TABS.decisions]: <IconGavel size={16} />,
  [ITEM_TABS.findings]: <IconBug size={16} />,
  [ITEM_TABS.ran]: <IconTerminal2 size={16} />,
  [ITEM_TABS.usage]: <IconChartBar size={16} />,
};

/** What an item's window reads besides the item itself. */
export interface ItemWindowProps {
  readonly projectId: string;
  readonly shift: ShiftDetail;
  readonly timeline: TimelineResponse | undefined;
  readonly decisions: ShiftDecisions;
  /** The item each decision came up in, by the decision's id. */
  readonly itemOfDecision: ReadonlyMap<string, string>;
  readonly onOpenReceipt: (receiptId: string) => void;
  readonly onOpenDecision: OpensDecision;
  readonly onFullDecision: (decision: ProjectDecision) => void;
}

/** Everything the shift's records hold of one item, read once for its tabs and for the one that is open. */
const useItemRecords = ({ projectId, shift, itemOfDecision, onOpenReceipt }: ItemWindowProps, item: ShiftItem) => {
  const receipt = useReceipt(projectId, shift.id, item.receiptId);
  const document = receipt.data;
  const parts = useMemo(() => (document === undefined ? undefined : receiptParts(document.markdown)), [document]);
  const context = useMemo(
    () => receiptContext({ projectId, shiftId: shift.id, folder: folderOf(document?.path ?? ""), receiptIds: new Set(shift.receipts.map(({ id }) => id)), onOpenReceipt }),
    [projectId, shift.id, shift.receipts, document?.path, onOpenReceipt],
  );
  return {
    receipt,
    parts,
    context,
    evidence: evidenceOfItem(shift, item, parts),
    review: reviewsOfItem(shift, item),
    decisionIds: new Set([...itemOfDecision].flatMap(([id, itemId]) => (itemId === item.id ? [id] : []))),
    findings: (shift.snags?.entries ?? []).filter((entry) => itemsNamed(entry, [item]).length > 0),
    checks: shift.checks.filter((check) => check.itemId === item.id),
  };
};

/** The tabs of the open item: always all of them, one with nothing in it greyed, and evidence that was asked for and is not there marked. */
export const ItemTabs = ({ item, tab, onTab, ...from }: ItemWindowProps & Readonly<{ item: ShiftItem; tab: ItemTab; onTab: (tab: ItemTab) => void }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const { parts, evidence, review, decisionIds, findings, checks } = useItemRecords(from, item);
  const noReceipt = item.receiptId === null;
  const judged = review.reviews.length > 0 || review.competition !== undefined;
  const about: Readonly<Record<ItemTab, Pick<RecordTab<ItemTab>, "empty" | "count" | "warns">>> = {
    [ITEM_TABS.plan]: { empty: false },
    [ITEM_TABS.receipt]: { empty: noReceipt },
    [ITEM_TABS.evidence]: { empty: !evidence.has && (noReceipt || parts !== undefined), count: evidence.files.length, warns: evidence.missing },
    [ITEM_TABS.review]: { empty: !judged, count: review.reviews.length, warns: review.open > 0 },
    [ITEM_TABS.decisions]: { empty: decisionIds.size === 0, count: decisionIds.size },
    [ITEM_TABS.findings]: { empty: findings.length === 0, count: findings.length },
    [ITEM_TABS.ran]: { empty: noReceipt && checks.length === 0 },
    [ITEM_TABS.usage]: { empty: noReceipt || (parts !== undefined && !hasUsage(parts)) },
  };
  return (
    <RecordTabs label={t("itemWindow.label")} value={tab} onChange={onTab} tabs={Object.values(ITEM_TABS).map((value) => ({ value, label: t(`itemWindow.tabs.${value}`), icon: TAB_ICONS[value], ...about[value] }))} />
  );
};

/** What each tab of an open item is drawn from. */
interface TabProps {
  readonly item: ShiftItem;
  readonly from: ItemWindowProps;
  readonly records: ReturnType<typeof useItemRecords>;
}

/** The section the plan opens at; undefined for the first. */
type OpensAt = Readonly<{ section: string | undefined }>;

/** What a tab says when the item has nothing for it. */
const Nothing = ({ tab }: Readonly<{ tab: Exclude<ItemTab, "plan" | "evidence"> }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  return <StateView state={{ kind: "empty", message: tab === ITEM_TABS.receipt ? t("floor.noReceipt") : t(`itemWindow.none.${tab}`) }} />;
};

/** A tab drawn from the receipt, once it is read; `without` for an item that has none. */
const FromReceipt = ({ item, records: { receipt, parts }, without, children }: Readonly<Pick<TabProps, "item" | "records"> & { without: ReactNode; children: ReactNode }>) =>
  item.receiptId === null ? without : (
    <QueryState isPending={receipt.isPending} error={receipt.error} hasData={parts !== undefined} onRetry={() => void receipt.refetch()}>
      {children}
    </QueryState>
  );

const PlanTab = ({ item, section, from: { projectId, shift, timeline } }: Omit<TabProps, "records"> & OpensAt) => <ItemView key={item.id} opensAt={section} projectId={projectId} shift={shift} item={item} timeline={timeline} />;

const ReceiptTab = ({ item, from: { projectId, shift, onOpenReceipt }, records }: TabProps) => (
  <FromReceipt item={item} records={records} without={<Nothing tab={ITEM_TABS.receipt} />}>
    {records.receipt.data !== undefined && <ReceiptView projectId={projectId} shiftId={shift.id} receipt={records.receipt.data} shift={shift} onOpenReceipt={onOpenReceipt} inItem />}
  </FromReceipt>
);

const EvidenceTab = ({ item, from: { projectId, shift }, records }: TabProps) => {
  const shown = <ItemEvidence projectId={projectId} shift={shift} item={item} evidence={records.evidence} parts={records.parts} context={records.context} />;
  return <FromReceipt item={item} records={records} without={shown}>{shown}</FromReceipt>;
};

const ReviewTab = ({ item, from: { projectId, shift }, records: { review } }: TabProps) =>
  review.reviews.length === 0 && review.competition === undefined ? <Nothing tab={ITEM_TABS.review} /> : <ItemReviews projectId={projectId} shift={shift} item={item} />;

const DecisionsTab = ({ from: { projectId, decisions, onOpenDecision, onFullDecision }, records: { decisionIds } }: Omit<TabProps, "item">) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  if (decisionIds.size === 0) return <Nothing tab={ITEM_TABS.decisions} />;
  return <ShiftDecisionCards projectId={projectId} found={decisions} only={decisionIds} empty={t("itemWindow.none.decisions")} onOpen={onOpenDecision} onFull={onFullDecision} />;
};

const FindingsTab = ({ from: { projectId, shift }, records: { findings } }: Omit<TabProps, "item">) =>
  findings.length === 0 ? <Nothing tab={ITEM_TABS.findings} /> : <ShiftFindings projectId={projectId} shift={shift} only={findings} />;

/** The checks the runtime recorded, then the commands the item's receipt holds. */
const RanTab = ({ item, from: { projectId, shift }, records }: TabProps) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const { checks, parts, context } = records;
  const ran = parts?.ran ?? null;
  const written = ran === null ? <Text size="sm" c="dimmed">{t("itemWindow.none.ran")}</Text> : <Blocks blocks={ran} context={context} />;
  return (
    <Stack gap="md">
      {checks.length > 0 && (
        <RecordPart title={t("receipt.parts.gates")} part="gates">
          <GateChecks checks={checks} />
        </RecordPart>
      )}
      <FromReceipt item={item} records={records} without={checks.length === 0 && <Nothing tab={ITEM_TABS.ran} />}>
        {item.receiptId !== null && (
          <RecordPart title={t("receipt.parts.ran")} part="ran">
            <RecordedCommands projectId={projectId} shiftId={shift.id} receiptId={item.receiptId} written={written} />
          </RecordPart>
        )}
      </FromReceipt>
    </Stack>
  );
};

const UsageTab = ({ item, records }: Omit<TabProps, "from">) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const { parts, context } = records;
  const nothing = <Nothing tab={ITEM_TABS.usage} />;
  return (
    <FromReceipt item={item} records={records} without={nothing}>
      {parts !== undefined && hasUsage(parts) ? (
        <RecordPart title={t("receipt.parts.sessions")} part="sessions">
          <ReceiptUsage parts={parts} context={context} />
        </RecordPart>
      ) : nothing}
    </FromReceipt>
  );
};

const TABS: Readonly<Record<ItemTab, ComponentType<TabProps & OpensAt>>> = {
  [ITEM_TABS.plan]: PlanTab,
  [ITEM_TABS.receipt]: ReceiptTab,
  [ITEM_TABS.evidence]: EvidenceTab,
  [ITEM_TABS.review]: ReviewTab,
  [ITEM_TABS.decisions]: DecisionsTab,
  [ITEM_TABS.findings]: FindingsTab,
  [ITEM_TABS.ran]: RanTab,
  [ITEM_TABS.usage]: UsageTab,
};

/** The open tab of an item: what the list asks for, its receipt, or one kind of record of it. */
export const ItemWindow = ({ item, tab, section, ...from }: ItemWindowProps & Readonly<{ item: ShiftItem; tab: ItemTab; section?: string | undefined }>) => {
  const records = useItemRecords(from, item);
  const Tab = TABS[tab];
  return (
    <div className={classes.window} data-testid="item-window" data-tab={tab}>
      <Tab item={item} section={section} from={from} records={records} />
    </div>
  );
};
