import type { FindingKind, RunDetail, RunFinding } from "@contracts/runs";
import { FINDING_KINDS, ITEM_STATES, REVIEW_STANDINGS, RUN_PLACES, RUN_STATES } from "@contracts/runs";
import { NAMESPACES } from "@core/constants";
import { Badge, Group, Stack, Text, UnstyledButton } from "@mantine/core";
import type { ProjectDecision } from "@shared/decisions/answer";
import type { OpensDecision } from "@shared/decisions/DecisionCard";
import { DIALOG_LEVEL } from "@shared/hooks/use-dialog-escape";
import { Inlines } from "@shared/markdown/Blocks";
import { InlineText } from "@shared/markdown/InlineText";
import { parseInline } from "@shared/markdown/parse";
import { CardGrid, CardTitle, ListCard } from "@shared/table/CardTitle";
import { Dialog } from "@shared/ui/Dialog";
import { Section } from "@shared/ui/Section";
import { StateView } from "@shared/ui/StateView";
import { IconAlertTriangle, IconChevronRight, IconCircleCheck, IconCircleX, IconGavel, IconListNumbers, IconReceipt } from "@tabler/icons-react";
import { type ReactNode, type Ref, useState } from "react";
import { useTranslation } from "react-i18next";
import { ITEM_COLOURS } from "./run-overview";
import { receiptLabel } from "./run-records";
import { ShiftDecisionCards, type ShiftDecisions, waitingIn } from "./shift-decisions";
import review from "./review.module.css";

const FINDING_ICONS: Readonly<Record<FindingKind, ReactNode>> = {
  [FINDING_KINDS.failed]: <IconCircleX size={16} color="var(--mantine-color-red-6)" />,
  [FINDING_KINDS.needsDecision]: <IconGavel size={16} color="var(--mantine-color-blue-6)" />,
  [FINDING_KINDS.unverified]: <IconAlertTriangle size={16} color="var(--mantine-color-yellow-7)" />,
  [FINDING_KINDS.finished]: <IconCircleCheck size={16} color="var(--mantine-color-teal-6)" />,
};

/** The colour each group's count wears. */
const FINDING_COLOURS: Readonly<Record<FindingKind, string>> = {
  [FINDING_KINDS.failed]: "red",
  [FINDING_KINDS.needsDecision]: "blue",
  [FINDING_KINDS.unverified]: "yellow",
  [FINDING_KINDS.finished]: "teal",
};

/** The groups of the summary, in the order a person needs them. */
const FINDING_ORDER: readonly FindingKind[] = [FINDING_KINDS.failed, FINDING_KINDS.needsDecision, FINDING_KINDS.unverified, FINDING_KINDS.finished];

/** Why an item is on its list, in words, with what its records name about it. */
const useReason = () => {
  const { t } = useTranslation(NAMESPACES.runs);
  return ({ kind, note }: RunFinding): string => {
    if (kind === FINDING_KINDS.finished) return t("review.why.finished");
    if (kind === FINDING_KINDS.failed) return t(note === null ? "review.why.stopped" : "review.why.failed");
    return t(note === null ? "review.why.noReceipt" : "review.why.unverified");
  };
};

/** One item of the summary as a card: its number, title and state, why it is listed, and its receipt, which a press opens. */
const FindingCard = ({ run, finding, onOpenReceipt }: Readonly<{ run: RunDetail; finding: RunFinding; onOpenReceipt: (receiptId: string) => void }>) => {
  const { t } = useTranslation(NAMESPACES.runs);
  const reasonOf = useReason();
  const { receiptId } = finding;
  const item = run.items.find((candidate) => candidate.id === finding.itemId);
  return (
    <ListCard onOpen={receiptId === null ? undefined : () => { onOpenReceipt(receiptId); }} data-testid="run-finding" data-kind={finding.kind} data-record={receiptId ?? ""}>
      <Stack gap="xs">
        <Group gap="sm" wrap="nowrap" align="flex-start" justify="space-between">
          <CardTitle size="sm" fw={600} style={{ overflowWrap: "anywhere" }}>
            <Inlines inline={parseInline(item === undefined ? finding.title : `${String(item.number)}. ${finding.title}`)} />
          </CardTitle>
          {item !== undefined && (
            <Text size="xs" fw={600} c={ITEM_COLOURS[item.state]} style={{ flex: "none" }}>
              {t(`item.${item.state}`)}
            </Text>
          )}
        </Group>
        <div>
          <Text size="sm">{reasonOf(finding)}</Text>
          {finding.note !== null && (
            <Text size="sm" c="dimmed" className={review.note}>
              <Inlines inline={parseInline(finding.note)} />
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

/** One group of the summary as a tile: its kind, how many it holds, and what a press lists. An empty one says so and opens nothing. */
const FindingTile = ({ kind, count, onOpen }: Readonly<{ kind: FindingKind; count: number; onOpen: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.runs);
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
      __vars={{ "--tile-colour": `var(--mantine-color-${FINDING_COLOURS[kind]}-6)`, "--tile-soft": `var(--mantine-color-${FINDING_COLOURS[kind]}-light)` }}
    >
      <span className={review.tileIcon} aria-hidden>
        {FINDING_ICONS[kind]}
      </span>
      <span className={review.tileCount} data-part="count">{count}</span>
      <span className={review.tileLabel}>{t(`review.kinds.${kind}`)}</span>
      <span className={review.tileOpens}>
        {empty ? t("review.nothing") : opens}
        {!empty && <IconChevronRight size={14} aria-hidden className={review.tileChevron} />}
      </span>
    </UnstyledButton>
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

interface ReviewProps {
  readonly run: RunDetail;
  readonly projectId: string;
  readonly decisions: ShiftDecisions;
  readonly onOpenReceipt: (receiptId: string) => void;
  readonly onOpenDecision: OpensDecision;
  readonly onFullDecision: (decision: ProjectDecision) => void;
  /** The heading of the open list, where the focus goes when the card that opened a record has left the list. */
  readonly listHeading: Ref<HTMLDivElement>;
}

/** What one tile holds, as a dialog of cards. It stays open under the record a card opens, so closing the record returns to it as it was. */
const FindingsDialog = ({ kind, onClose, run, projectId, decisions, onOpenReceipt, onOpenDecision, onFullDecision, listHeading }: Readonly<ReviewProps & { kind: FindingKind | null; onClose: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.runs);
  const findings = run.review.findings.filter((finding) => finding.kind === kind);
  return (
    <Dialog
      opened={kind !== null}
      onClose={onClose}
      size="xl"
      // A record opened from the list opens over it, whichever of the two the page drew first.
      zIndex={DIALOG_LEVEL - 1}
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
          <ShiftDecisionCards run={run} projectId={projectId} found={decisions} only={waitingIn(run)} empty={t("review.nothingLeft")} onOpen={onOpenDecision} onFull={onFullDecision} />
        )}
        {kind !== null && kind !== FINDING_KINDS.needsDecision && (findings.length === 0 ? (
          <StateView state={{ kind: "empty", message: t("review.nothingLeft") }} />
        ) : (
          <CardGrid>
            {findings.map((finding) => <FindingCard key={finding.itemId ?? finding.title} run={run} finding={finding} onOpenReceipt={onOpenReceipt} />)}
          </CardGrid>
        ))}
      </div>
    </Dialog>
  );
};

/**
 * The run's summary: how many items failed, wait for a decision, went unchecked or finished, as
 * tiles that each list theirs as cards in a dialog, and the receipts to read first. While the shift
 * runs it is its progress; once it has ended it is the morning review.
 */
export const RunReviewCard = (props: Readonly<ReviewProps>) => {
  const { run, onOpenReceipt } = props;
  const { t } = useTranslation(NAMESPACES.runs);
  const [listed, setListed] = useState<FindingKind | null>(null);
  const running = run.place === RUN_PLACES.live && run.state === RUN_STATES.armed;
  const first = run.review.first.map((id) => run.receipts.find((receipt) => receipt.id === id)).filter((receipt) => receipt !== undefined);
  return (
    <Section title={t(running ? "review.progress" : "review.morning")}>
      <div data-testid="run-review" data-mode={running ? "progress" : "morning"}>
        <ReviewCounts run={run} />
        <Stack gap="md">
          <div className={review.tiles}>
            {FINDING_ORDER.map((kind) => (
              <FindingTile key={kind} kind={kind} count={run.review.findings.filter((finding) => finding.kind === kind).length} onOpen={() => { setListed(kind); }} />
            ))}
          </div>
          <Stack gap="xs" data-testid="review-first">
            <Group gap={6}>
              <IconListNumbers size={16} />
              <Text size="sm" fw={600}>
                {t("review.first")}
              </Text>
              <Badge variant="light" color="gray" size="sm">
                {t(run.review.recordedOrder ? "review.recordedOrder" : "review.suggestedOrder")}
              </Badge>
            </Group>
            {first.length === 0 ? (
              <Text size="sm" c="dimmed">
                {t("review.nothingYet")}
              </Text>
            ) : (
              <ol className={review.steps}>
                {first.map((receipt) => (
                  <li key={receipt.id} className={review.step}>
                    <UnstyledButton className={review.stepButton} onClick={() => { onOpenReceipt(receipt.id); }} data-testid="review-step">
                      {/* The step is a flex row beside its number; the label stays one run of text. */}
                      <span>
                        <InlineText text={receiptLabel(run, receipt)} />
                      </span>
                    </UnstyledButton>
                  </li>
                ))}
              </ol>
            )}
          </Stack>
        </Stack>
      </div>
      <FindingsDialog {...props} kind={listed} onClose={() => { setListed(null); }} />
    </Section>
  );
};
