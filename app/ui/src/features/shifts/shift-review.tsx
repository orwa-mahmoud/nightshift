import type { ShiftDetail, ShiftFinding } from "@contracts/shifts";
import { AGENT_ROLES, FINDING_KINDS, ITEM_STATES, REVIEW_STANDINGS, SHIFT_PLACES, SHIFT_STATES } from "@contracts/shifts";
import { NAMESPACES } from "@core/constants";
import { Badge, Group, Stack, Text, UnstyledButton } from "@mantine/core";
import type { ProjectDecision } from "@shared/decisions/answer";
import type { OpensDecision } from "@shared/decisions/DecisionCard";
import { InlineText } from "@shared/markdown/InlineText";
import { useReceiptLabel } from "@shared/records/receipt-label";
import { asksForNoChecks } from "@shared/records/shift-lines";
import { CardGrid, CardTitle, ListCard } from "@shared/table/CardTitle";
import { Dialog } from "@shared/ui/Dialog";
import { Section } from "@shared/ui/Section";
import { StateView } from "@shared/ui/StateView";
import { IconAlertTriangle, IconChevronRight, IconCircleCheck, IconCircleMinus, IconCircleX, IconGavel, IconListNumbers, IconReceipt } from "@tabler/icons-react";
import { type ReactNode, type Ref } from "react";
import { useTranslation } from "react-i18next";
import { AcceptItems } from "./AcceptItems";
import { type FindingGroup, groupOf, UNASKED, whyKey } from "./findings";
import { ITEM_TABS, type OpensItem } from "./item-records";
import { ItemStanding } from "./ItemStanding";
import { movedItems } from "./moved-work";
import { ShiftDecisionCards, type ShiftDecisions, waitingIn } from "./shift-decisions";
import review from "./review.module.css";

const FINDING_ICONS: Readonly<Record<FindingGroup, ReactNode>> = {
  [FINDING_KINDS.failed]: <IconCircleX size={16} color="var(--mantine-color-red-6)" />,
  [FINDING_KINDS.needsDecision]: <IconGavel size={16} color="var(--mantine-color-blue-6)" />,
  [FINDING_KINDS.unverified]: <IconAlertTriangle size={16} color="var(--mantine-color-yellow-7)" />,
  [FINDING_KINDS.finished]: <IconCircleCheck size={16} color="var(--mantine-color-teal-6)" />,
  [UNASKED]: <IconCircleMinus size={16} color="var(--mantine-color-dimmed)" />,
};

/** The colour each group's count wears. */
const FINDING_COLOURS: Readonly<Record<FindingGroup, string>> = {
  [FINDING_KINDS.failed]: "red",
  [FINDING_KINDS.needsDecision]: "blue",
  [FINDING_KINDS.unverified]: "yellow",
  [FINDING_KINDS.finished]: "teal",
  [UNASKED]: "gray",
};

/** The groups of the summary, in the order a person needs them. */
const FINDING_ORDER: readonly FindingGroup[] = [FINDING_KINDS.failed, FINDING_KINDS.needsDecision, FINDING_KINDS.unverified, FINDING_KINDS.finished, UNASKED];

/** One item of the summary as a card: its number, title and state, and why it is listed; a press opens its receipt, or the item itself where it has none. */
const FindingCard = ({ projectId, shift, finding, onOpenReceipt, onOpenItem }: Readonly<{ projectId: string; shift: ShiftDetail; finding: ShiftFinding; onOpenReceipt: (receiptId: string) => void; onOpenItem: OpensItem }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const { receiptId } = finding;
  const item = shift.items.find((candidate) => candidate.id === finding.itemId);
  const opens = (): (() => void) | undefined => {
    if (receiptId !== null) return () => { onOpenReceipt(receiptId); };
    return item === undefined ? undefined : () => { onOpenItem(item.id, ITEM_TABS.overview); };
  };
  return (
    <ListCard onOpen={opens()} data-testid="shift-finding" data-kind={finding.kind} data-record={receiptId ?? ""}>
      <Stack gap="xs">
        <Group gap="sm" wrap="nowrap" align="flex-start" justify="space-between">
          <CardTitle size="sm" fw={600} style={{ overflowWrap: "anywhere" }}>
            <InlineText text={item === undefined ? finding.title : `${String(item.number)}. ${finding.title}`} />
          </CardTitle>
          {item !== undefined && <ItemStanding projectId={projectId} item={item} draft={movedItems(shift).get(item.id)} />}
        </Group>
        <div>
          <Text size="sm">{t(whyKey(groupOf(shift, finding), finding.note))}</Text>
          {finding.note !== null && (
            <Text size="sm" c="dimmed" className={review.note}>
              <InlineText text={finding.note} />
            </Text>
          )}
        </div>
        {receiptId === null ? (
          <Text size="xs" c="dimmed">{t("floor.noReceipt")}</Text>
        ) : (
          <Group gap={6} c="var(--mantine-color-anchor)">
            <IconReceipt size={14} />
            <Text size="xs" fw={500}>{t("actions.openReceipt")}</Text>
          </Group>
        )}
      </Stack>
    </ListCard>
  );
};

/** One group of the summary as a tile: its kind, how many it holds, and what a press lists. An empty one is only its name and a zero, and opens nothing. */
const FindingTile = ({ kind, count, onOpen }: Readonly<{ kind: FindingGroup; count: number; onOpen: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const empty = count === 0;
  const opens = t(kind === FINDING_KINDS.needsDecision ? "review.showDecisions" : "review.showItems");
  return (
    // An empty tile keeps its place in the Tab order, so the focus has somewhere to return to when its last card leaves.
    <UnstyledButton
      className={review.tile}
      onClick={() => { if (!empty) onOpen(); }}
      aria-disabled={empty}
      aria-haspopup="dialog"
      data-empty={empty}
      data-testid="review-group"
      data-kind={kind}
      __vars={{ "--tile-colour": `var(--mantine-color-${FINDING_COLOURS[kind]}-6)`, "--tile-count": `var(--mantine-color-${FINDING_COLOURS[kind]}-text)`, "--tile-soft": `var(--mantine-color-${FINDING_COLOURS[kind]}-light)` }}
    >
      <span className={review.tileIcon} aria-hidden>
        {FINDING_ICONS[kind]}
      </span>
      <span className={review.tileCount} data-part="count">{count}</span>
      <span className={review.tileLabel}>{t(`review.kinds.${kind}`)}</span>
      {!empty && (
        <span className={review.tileOpens}>
          {opens}
          <IconChevronRight size={14} aria-hidden className={review.tileChevron} />
        </span>
      )}
    </UnstyledButton>
  );
};

/** The words of each count, by the name its badge carries. */
const COUNT_WORDS = { reviewed: "reviewed", "sent-back": "sentBack", waiting: "waiting" } as const;

/** How the shift's finished items stand with the person: comments still open, and how many were reviewed, sent back or wait. */
const ReviewCounts = ({ projectId, shift }: Readonly<{ projectId: string; shift: ShiftDetail }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  // Only a finished item is reviewed; one still open waits for the shift, not for the person.
  const finished = new Set(shift.items.filter((item) => item.state === ITEM_STATES.ticked).map((item) => item.id));
  const of = shift.reviews.filter((review) => finished.has(review.itemId));
  if (of.length === 0) return null;
  const count = (standing: string) => of.filter((review) => review.standing === standing).length;
  const open = shift.reviews.reduce((sum, review) => sum + review.open, 0);
  const counts = [
    { key: "reviewed", color: "teal", number: count(REVIEW_STANDINGS.reviewed) },
    { key: "sent-back", color: "orange", number: count(REVIEW_STANDINGS.sentBack) },
    { key: "waiting", color: "gray", number: count(REVIEW_STANDINGS.waiting) },
  ] as const;
  return (
    <Group gap="xs" mb="sm" data-testid="review-counts">
      {open > 0 && (
        <Badge variant="outline" color="orange" data-count="open">
          {t("itemReview.counts.open", { count: open })}
        </Badge>
      )}
      {counts.filter(({ number }) => number > 0).map(({ key, color, number }) => (
        <Badge key={key} variant="light" color={color} data-count={key}>
          {t(`itemReview.counts.${COUNT_WORDS[key]}`, { count: number })}
        </Badge>
      ))}
      <AcceptItems projectId={projectId} shift={shift} />
    </Group>
  );
};

interface FindingsProps {
  readonly shift: ShiftDetail;
  /** The tile whose cards are listed; null while the list is closed. */
  readonly kind: FindingGroup | null;
  readonly onClose: () => void;
  readonly projectId: string;
  readonly decisions: ShiftDecisions;
  readonly onOpenReceipt: (receiptId: string) => void;
  readonly onOpenItem: OpensItem;
  readonly onOpenDecision: OpensDecision;
  readonly onFullDecision: (decision: ProjectDecision) => void;
  /** The heading of the open list, where the focus goes when the card that opened a record has left the list. */
  readonly listHeading: Ref<HTMLDivElement>;
}

/**
 * What one tile holds, as a dialog of cards. It stays open under the record a card opens, so closing
 * the record returns to it as it was; the page draws it before its record readers, which open over it.
 */
export const FindingsDialog = ({ kind, onClose, shift, projectId, decisions, onOpenReceipt, onOpenItem, onOpenDecision, onFullDecision, listHeading }: Readonly<FindingsProps>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const findings = shift.review.findings.filter((finding) => groupOf(shift, finding) === kind);
  return (
    <Dialog
      opened={kind !== null}
      onClose={onClose}
      size="xl"
      title={
        kind === null ? null : (
          <Group ref={listHeading} gap={8} tabIndex={-1} data-autofocus style={{ outline: "none" }}>
            {FINDING_ICONS[kind]}
            <Text fw={600}>{t(`review.kinds.${kind}`)}</Text>
            <Badge variant="light" color={FINDING_COLOURS[kind]} size="sm">{findings.length}</Badge>
          </Group>
        )
      }
    >
      <div data-testid="review-findings" data-kind={kind ?? ""}>
        {kind === FINDING_KINDS.needsDecision && (
          <ShiftDecisionCards projectId={projectId} found={decisions} only={waitingIn(shift)} empty={t("review.nothingLeft")} onOpen={onOpenDecision} onFull={onFullDecision} />
        )}
        {kind !== null && kind !== FINDING_KINDS.needsDecision && (findings.length === 0 ? (
          <StateView state={{ kind: "empty", message: t("review.nothingLeft") }} />
        ) : (
          <CardGrid>
            {findings.map((finding) => <FindingCard key={finding.itemId ?? finding.title} projectId={projectId} shift={shift} finding={finding} onOpenReceipt={onOpenReceipt} onOpenItem={onOpenItem} />)}
          </CardGrid>
        ))}
      </div>
    </Dialog>
  );
};

/**
 * The shift's summary: how many items failed, wait for a decision, went unchecked or finished, as
 * tiles that each open the list of theirs, and the receipts to read first. While the shift
 * runs it is its progress; once it has ended it is the morning review.
 */
export const ShiftReviewCard = ({ projectId, shift, onOpenReceipt, onList }: Readonly<{ projectId: string; shift: ShiftDetail; onOpenReceipt: (receiptId: string) => void; onList: (kind: FindingGroup) => void }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const labelOf = useReceiptLabel();
  const left = shift.gone !== undefined && shift.role !== AGENT_ROLES.coordinator;
  const running = shift.place === SHIFT_PLACES.live && shift.state === SHIFT_STATES.armed && !left;
  // What holds something comes before the empty ones, each in the order a person needs them.
  // Of what was not checked, only the group that fits what the shift was asked for keeps its place while empty.
  const unfit = asksForNoChecks(shift) ? FINDING_KINDS.unverified : UNASKED;
  const tiles = FINDING_ORDER.map((kind) => ({ kind, count: shift.review.findings.filter((finding) => groupOf(shift, finding) === kind).length }))
    .filter(({ kind, count }) => count > 0 || kind !== unfit)
    .toSorted((left, right) => Number(left.count === 0) - Number(right.count === 0));
  const first = shift.review.first.map((id) => shift.receipts.find((receipt) => receipt.id === id)).filter((receipt) => receipt !== undefined);
  return (
    <Section title={t(running ? "review.progress" : "review.morning")}>
      <div data-testid="shift-review" data-mode={running ? "progress" : "morning"}>
        <ReviewCounts projectId={projectId} shift={shift} />
        <Stack gap="md">
          <div className={review.tiles}>
            {tiles.map(({ kind, count }) => (
              <FindingTile key={kind} kind={kind} count={count} onOpen={() => { onList(kind); }} />
            ))}
          </div>
          {first.length > 0 && (
            <Stack gap="xs" data-testid="review-first">
              <Group gap={6}>
                <IconListNumbers size={16} />
                <Text size="sm" fw={600}>
                  {t("review.first")}
                </Text>
                <Badge variant="light" color="gray" size="sm">
                  {t(shift.review.recordedOrder ? "review.recordedOrder" : "review.suggestedOrder")}
                </Badge>
              </Group>
              <ol className={review.steps}>
                {first.map((receipt) => (
                  <li key={receipt.id} className={review.step}>
                    <UnstyledButton className={review.stepButton} onClick={() => { onOpenReceipt(receipt.id); }} data-testid="review-step">
                      {/* The step is a flex row beside its number; the label stays one run of text. */}
                      <span>
                        <InlineText text={labelOf(shift, receipt)} />
                      </span>
                    </UnstyledButton>
                  </li>
                ))}
              </ol>
            </Stack>
          )}
        </Stack>
      </div>
    </Section>
  );
};
