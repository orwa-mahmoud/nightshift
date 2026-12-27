import type { ShiftDetail, ShiftItem } from "@contracts/shifts";
import type { TimelineResponse } from "@contracts/timeline";
import { NAMESPACES } from "@core/constants";
import { Stack, Text } from "@mantine/core";
import type { ProjectDecision } from "@shared/decisions/answer";
import type { OpensDecision } from "@shared/decisions/DecisionCard";
import { Blocks } from "@shared/markdown/Blocks";
import { useReceipt } from "@shared/records/api";
import { GateChecks } from "@shared/records/GateChecks";
import { folderOf, receiptContext } from "@shared/records/receipt-context";
import { receiptParts } from "@shared/records/receipt-parts";
import { hasUsage, ReceiptUsage } from "@shared/records/ReceiptUsage";
import { ReceiptView } from "@shared/records/ReceiptView";
import { RecordPart } from "@shared/records/RecordPart";
import { type RecordTab, RecordTabs } from "@shared/records/RecordTabs";
import { RecordedCommands } from "@shared/records/WhatRan";
import { QueryState } from "@shared/ui/QueryState";
import { StateView } from "@shared/ui/StateView";
import { IconBug, IconChartBar, IconEyeCheck, IconGavel, IconListDetails, IconPaperclip, IconReceipt, IconTerminal2 } from "@tabler/icons-react";
import { type ReactNode, useMemo } from "react";
import { useTranslation } from "react-i18next";
import { evidenceOfItem, ItemEvidence } from "./ItemEvidence";
import { ITEM_TABS, itemsNamed, type ItemTab } from "./item-records";
import { ItemReviews, reviewsOfItem } from "./ItemReviews";
import { ItemView } from "./ItemView";
import classes from "./item-window.module.css";
import { ShiftDecisionCards, type ShiftDecisions } from "./shift-decisions";
import { Snags } from "./shift-records";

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

/** The open tab of an item: what the list asks for, its receipt, or one kind of record of it. */
export const ItemWindow = ({ item, tab, ...from }: ItemWindowProps & Readonly<{ item: ShiftItem; tab: ItemTab }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const { projectId, shift, timeline, decisions, onOpenReceipt, onOpenDecision, onFullDecision } = from;
  const { receipt, parts, context, evidence, review, decisionIds, findings, checks } = useItemRecords(from, item);
  const { receiptId } = item;
  const nothing = (tabWithout: Exclude<ItemTab, "plan" | "evidence">) => <StateView state={{ kind: "empty", message: tabWithout === ITEM_TABS.receipt ? t("floor.noReceipt") : t(`itemWindow.none.${tabWithout}`) }} />;
  /** A tab drawn from the receipt, once it is read. */
  const fromReceipt = (drawn: () => ReactNode, without: ReactNode) =>
    receiptId === null ? without : (
      <QueryState isPending={receipt.isPending} error={receipt.error} hasData={parts !== undefined} onRetry={() => void receipt.refetch()}>
        {drawn()}
      </QueryState>
    );
  const drawTab: Readonly<Record<ItemTab, () => ReactNode>> = {
    [ITEM_TABS.plan]: () => <ItemView projectId={projectId} shift={shift} item={item} timeline={timeline} />,
    [ITEM_TABS.receipt]: () => fromReceipt(() => receipt.data !== undefined && <ReceiptView projectId={projectId} shiftId={shift.id} receipt={receipt.data} shift={shift} onOpenReceipt={onOpenReceipt} inItem />, nothing(ITEM_TABS.receipt)),
    [ITEM_TABS.evidence]: () => {
      const shown = <ItemEvidence projectId={projectId} shift={shift} item={item} evidence={evidence} parts={parts} context={context} />;
      return fromReceipt(() => shown, shown);
    },
    [ITEM_TABS.review]: () => (review.reviews.length === 0 && review.competition === undefined ? nothing(ITEM_TABS.review) : <ItemReviews projectId={projectId} shift={shift} item={item} />),
    [ITEM_TABS.decisions]: () => (decisionIds.size === 0 ? nothing(ITEM_TABS.decisions) : <ShiftDecisionCards projectId={projectId} found={decisions} only={decisionIds} empty={t("itemWindow.none.decisions")} onOpen={onOpenDecision} onFull={onFullDecision} />),
    [ITEM_TABS.findings]: () => (findings.length === 0 ? nothing(ITEM_TABS.findings) : <Snags projectId={projectId} shift={shift} only={findings} />),
    [ITEM_TABS.ran]: () => (
      <Stack gap="md">
        {checks.length > 0 && (
          <RecordPart title={t("receipt.parts.gates")} part="gates">
            <GateChecks checks={checks} />
          </RecordPart>
        )}
        {fromReceipt(
          () => receiptId !== null && (
            <RecordPart title={t("receipt.parts.ran")} part="ran">
              <RecordedCommands projectId={projectId} shiftId={shift.id} receiptId={receiptId} written={parts === undefined || parts.ran === null ? <Text size="sm" c="dimmed">{t("itemWindow.none.ran")}</Text> : <Blocks blocks={parts.ran} context={context} />} />
            </RecordPart>
          ),
          checks.length === 0 && nothing(ITEM_TABS.ran),
        )}
      </Stack>
    ),
    [ITEM_TABS.usage]: () => fromReceipt(
      () => parts !== undefined && (hasUsage(parts) ? (
        <RecordPart title={t("receipt.parts.sessions")} part="sessions">
          <ReceiptUsage parts={parts} context={context} />
        </RecordPart>
      ) : nothing(ITEM_TABS.usage)),
      nothing(ITEM_TABS.usage),
    ),
  };
  return <div className={classes.window} data-testid="item-window" data-tab={tab}>{drawTab[tab]()}</div>;
};
