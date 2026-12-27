import type { ItemState, ReceiptDocument, ShiftDetail } from "@contracts/shifts";
import { EVIDENCE_KINDS, FINDING_KINDS, ITEM_STATES, RECEIPT_KINDS, SHIFT_STATES } from "@contracts/shifts";
import { NAMESPACES } from "@core/constants";
import { Badge, Group, Paper, Stack, Text } from "@mantine/core";
import { RecordSignatures } from "@shared/attestation/RecordSignatures";
import { IconAlignLeft, IconArrowBackUp, IconBulb, IconChartBar, IconChecks, IconDatabase, IconEyeOff, IconFiles, IconGavel, IconListCheck, IconPackage, IconPaperclip, IconShieldCheck, IconTarget, IconTerminal2, type TablerIcon } from "@tabler/icons-react";
import { useFormat } from "@shared/format";
import { Blocks } from "@shared/markdown/Blocks";
import type { RecordSection } from "@shared/markdown/parse";
import { sectionKey } from "@shared/markdown/parse";
import { modelNameOf } from "@shared/models/models";
import { Fragment, type ReactNode, useMemo } from "react";
import { useTranslation } from "react-i18next";
import { GateChecks } from "./GateChecks";
import { Fact, RecordPart } from "./RecordPart";
import { type RecordSectionEntry, RecordSections } from "./RecordSections";
import { folderOf, receiptContext } from "./receipt-context";
import type { ReceiptParts, ReceiptSectionKind, ReceiptSession } from "./receipt-parts";
import { answeredCriteria, criteriaSection, RECEIPT_SECTIONS, receiptParts, saysNone } from "./receipt-parts";
import { CommentedPart, commentsOn, ReviewBar } from "./ReceiptReview";
import { asksForNoChecks } from "./shift-lines";
import { WhatRan } from "./WhatRan";
import { isoOfEpoch } from "@core/time";
import { ReceiptEvidence } from "./ReceiptEvidence";
import { hasUsage, ReceiptUsage } from "./ReceiptUsage";
import { Cards, Criteria, Outputs, StatedChecks, Steps } from "./ReceiptSections";

const STATE_COLOURS: Readonly<Record<ItemState, string>> = {
  [ITEM_STATES.open]: "gray",
  [ITEM_STATES.ticked]: "teal",
  [ITEM_STATES.stopped]: "orange",
};

/** The icon each known section has in the list of the receipt's parts. */
const SECTION_ICONS: Readonly<Record<ReceiptSectionKind, TablerIcon>> = {
  criteria: IconTarget,
  delivered: IconPackage,
  approach: IconBulb,
  rejected: IconArrowBackUp,
  checks: IconChecks,
  database: IconDatabase,
  notVerified: IconEyeOff,
  evidence: IconPaperclip,
  steps: IconListCheck,
  outputs: IconFiles,
  parked: IconGavel,
};

const partIcon = (Icon: TablerIcon) => <Icon size={16} aria-hidden />;

const SECTION_KINDS = new Map<string, ReceiptSectionKind>(Object.entries(RECEIPT_SECTIONS).map(([kind, key]) => [key, kind as ReceiptSectionKind]));

interface Props {
  readonly projectId: string;
  readonly shiftId: string;
  readonly receipt: ReceiptDocument;
  /** The shift the receipt belongs to: its items, its recorded checks and its evidence files. */
  readonly shift: ShiftDetail | null;
  /** Opens another receipt of the shift, where the view can. */
  readonly onOpenReceipt?: ((receiptId: string) => void) | undefined;
  /** Whether it stands in its item's window, where what ran and what it took have tabs of their own; it then shows one section at a time. */
  readonly inItem?: boolean;
}

/** The receipt's header: which item it is, how it stands, when and how long, and who worked it. */
const Header = ({ parts, projectId, receipt, shift }: Readonly<{ parts: ReceiptParts } & Pick<Props, "projectId" | "receipt" | "shift">>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const { t: tAgents } = useTranslation(NAMESPACES.agents);
  const format = useFormat();
  const item = shift?.items.find((candidate) => candidate.id === receipt.itemId);
  const number = item?.number ?? parts.number;
  const working = parts.sessions.reduce((sum, session) => sum + session.workingSeconds, 0);
  const paused = parts.sessions.reduce((sum, session) => sum + session.pausedSeconds, 0);
  const start = parts.sessions.length === 0 ? null : Math.min(...parts.sessions.map((session) => session.start));
  const end = parts.sessions.length === 0 ? null : Math.max(...parts.sessions.map((session) => session.end));
  const workers = [...new Map(parts.sessions.filter((session) => session.host !== null).map((session) => [`${session.host ?? ""}/${session.model ?? ""}`, session])).values()];
  const span = (from: number, to: number) => format.range(isoOfEpoch(from), isoOfEpoch(to));
  const worker = (session: ReceiptSession): string => {
    const host = session.host ?? "";
    const hostName = tAgents(`hosts.${host}`, { defaultValue: host });
    return `${hostName} · ${modelNameOf(session.model ?? "") ?? t("modelNotRecorded")}`;
  };
  return (
    <Paper withBorder radius="md" p="md" data-part="header" component="header">
      <Stack gap="sm">
        <Group justify="space-between" wrap="nowrap" align="flex-start">
          <Stack gap={2} miw={0}>
            {number !== null && (
              <Text size="xs" c="dimmed">
                {t("floor.item", { number })}
              </Text>
            )}
          </Stack>
          {item !== undefined && (
            <Badge variant="light" color={STATE_COLOURS[item.state]} style={{ flex: "none" }} data-testid="receipt-state">
              {t(`item.${item.state}`)}
            </Badge>
          )}
        </Group>
        <RecordSignatures projectId={projectId} targets={[receipt.id, ...(receipt.itemId === null ? [] : [receipt.itemId])]} />
        <Group gap="xl" align="flex-start" style={{ rowGap: "var(--mantine-spacing-xs)" }}>
          {start !== null && end !== null && (
            <Fact label={t("receipt.when")}>
              {span(start, end)}
            </Fact>
          )}
          {parts.sessions.length > 0 && (
            <Fact label={t("receipt.time")}>
              {t("receipt.worked", { time: format.duration(working) })}
              {paused > 0 && ` · ${t("receipt.paused", { time: format.duration(paused) })}`}
            </Fact>
          )}
          {parts.countedWith !== null && (
            <Fact label={t("receipt.timeAndUsage")}>
              {t("countedWith", { item: parts.countedWith })}
            </Fact>
          )}
          {workers.length > 0 && (
            <Fact label={t("receipt.agents")}>
              {format.names(workers.map(worker))}
            </Fact>
          )}
        </Group>
      </Stack>
    </Paper>
  );
};

/**
 * One item's receipt, laid out by its parts: a header card, then its sections in the order it
 * writes them, each drawn for what it is, then what ran and what it took. A section the app does
 * not know shows as its text.
 */
export const ReceiptView = ({ projectId, shiftId, receipt, shift, onOpenReceipt, inItem = false }: Readonly<Props>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const parts = useMemo(() => receiptParts(receipt.markdown), [receipt.markdown]);
  const folder = folderOf(receipt.path);
  const evidence = shift?.evidence;
  const receipts = shift?.receipts;
  const evidencePaths = useMemo(() => new Set((evidence ?? []).filter((entry) => entry.kind === EVIDENCE_KINDS.file).map((entry) => entry.path)), [evidence]);
  const receiptIds = useMemo(() => new Set((receipts ?? []).map((entry) => entry.id)), [receipts]);
  const context = useMemo(() => receiptContext({ projectId, shiftId, folder, receiptIds, onOpenReceipt }), [projectId, shiftId, folder, receiptIds, onOpenReceipt]);
  const checks = (shift?.checks ?? []).filter((check) => receipt.itemId !== null && check.itemId === receipt.itemId);
  const unverified = shift !== null && !asksForNoChecks(shift) && shift.review.findings.some((finding) => finding.kind === FINDING_KINDS.unverified && finding.receiptId === receipt.id);
  const gates = checks.length > 0 && {
    key: "gates",
    title: t("receipt.parts.gates"),
    icon: partIcon(IconShieldCheck),
    content: (
      <RecordPart title={t("receipt.parts.gates")} part="gates">
        <GateChecks checks={checks} />
      </RecordPart>
    ),
  };
  // What a person said about this receipt, and what they decided. A filed shift's records are closed.
  const item = shift?.items.find((candidate) => receipt.itemId !== null && candidate.id === receipt.itemId) ?? null;
  const review = shift?.reviews.find((candidate) => candidate.receiptId === receipt.id) ?? null;
  const reviewable = receipt.kind === RECEIPT_KINDS.receipt && item !== null;
  const canWrite = reviewable && shift?.archive === null;
  const target = { projectId, shiftId, receiptId: receipt.id };
  const kindOf = (section: RecordSection) => SECTION_KINDS.get(sectionKey(section.heading));
  // What the item promised comes first: its criteria from the punch list, each with the receipt's answer.
  const promised = item?.criteria ?? [];
  const criteria = criteriaSection(parts.sections);
  const answered = answeredCriteria(promised, criteria?.blocks ?? []);
  const criteriaNotes = (criteria?.blocks ?? []).filter((block) => block.kind !== "list");
  const hasChecksSection = parts.sections.some((section) => kindOf(section) === "checks");
  // A section that says none, and that nobody commented on, is named in one line with the others like it.
  const isEmpty = (section: RecordSection) => saysNone(section.blocks) && commentsOn(review, section.heading).length === 0;
  const sections = parts.sections.filter((section) => section !== criteria);
  const empty = sections.filter(isEmpty);

  const contentOf = (kind: ReceiptSectionKind | undefined, { blocks }: RecordSection): ReactNode => {
    switch (kind) {
      case "checks":
        return <StatedChecks blocks={blocks} context={context} />;
      case "evidence":
        return <ReceiptEvidence blocks={blocks} context={context} projectId={projectId} shiftId={shiftId} receiptId={receipt.id} item={item === null ? parts.title : `${String(item.number)}. ${item.title}`} hasFile={(path) => evidencePaths.has(`${folder}/${path}`)} />;
      case "steps":
        return <Steps blocks={blocks} context={context} />;
      case "outputs":
        return <Outputs blocks={blocks} context={context} />;
      case "parked":
        return <Cards blocks={blocks} context={context} />;
      default:
        return <Blocks blocks={blocks} context={context} />;
    }
  };

  const written = sections.filter((section) => !isEmpty(section));
  const header = <Header parts={parts} projectId={projectId} receipt={receipt} shift={shift} />;
  const reviewBar = reviewable && item.state === ITEM_STATES.ticked && <ReviewBar target={target} review={review} canWrite={canWrite} running={shift?.state === SHIFT_STATES.armed} />;
  const saysNothing = empty.length > 0 && (
    <Text size="sm" c="dimmed" data-testid="receipt-none">
      {t("receipt.none", { sections: empty.map((section) => section.heading).join(" · ") })}
    </Text>
  );
  // What it promised and how it went, before a person's verdict on it.
  const opening: readonly (RecordSectionEntry | false)[] = [
    (answered.length > 0 || criteriaNotes.length > 0) && {
      key: "criteria",
      title: criteria?.heading ?? t("receipt.parts.criteria"),
      icon: partIcon(SECTION_ICONS.criteria),
      comments: commentsOn(review, criteria?.heading ?? t("receipt.parts.criteria")).length,
      content: (
        <CommentedPart target={target} title={criteria?.heading ?? t("receipt.parts.criteria")} part="criteria" review={review} canWrite={canWrite && criteria !== undefined}>
          <Criteria criteria={answered} notes={criteriaNotes} context={context} />
        </CommentedPart>
      ),
    },
    parts.lead.length > 0 && {
      key: "summary",
      title: t("receipt.parts.summary"),
      icon: partIcon(IconAlignLeft),
      content: (
        <RecordPart title={t("receipt.parts.summary")} part="summary">
          <Blocks blocks={parts.lead} context={context} />
        </RecordPart>
      ),
    },
  ];
  const told: readonly (RecordSectionEntry | false)[] = [
    !hasChecksSection && gates,
    ...written.flatMap((section, index) => {
      const kind = kindOf(section);
      const warns = kind === "notVerified" && unverified;
      return [
        {
          key: `${String(index)}-${section.heading}`,
          title: section.heading,
          icon: partIcon(kind === undefined ? IconAlignLeft : SECTION_ICONS[kind]),
          warns,
          comments: commentsOn(review, section.heading).length,
          content: (
            <CommentedPart target={target} title={section.heading} part={kind ?? "text"} warns={warns} review={review} canWrite={canWrite}>
              {contentOf(kind, section)}
            </CommentedPart>
          ),
        },
        kind === "checks" && gates,
      ];
    }),
  ];
  const recorded: readonly (RecordSectionEntry | false)[] = [
    parts.ran !== null && {
      key: "ran",
      title: t("receipt.parts.ran"),
      icon: partIcon(IconTerminal2),
      content: (
        <RecordPart title={t("receipt.parts.ran")} part="ran">
          <WhatRan projectId={projectId} shiftId={shiftId} receiptId={receipt.id} written={<Blocks blocks={parts.ran} context={context} />} />
        </RecordPart>
      ),
    },
    hasUsage(parts) && {
      key: "sessions",
      title: t("receipt.parts.sessions"),
      icon: partIcon(IconChartBar),
      content: (
        <RecordPart title={t("receipt.parts.sessions")} part="sessions">
          <ReceiptUsage parts={parts} context={context} />
        </RecordPart>
      ),
    },
  ];
  const shown = (list: readonly (RecordSectionEntry | false)[]) => list.filter((section) => section !== false);
  if (inItem) {
    return (
      <div data-testid="receipt-view">
        <RecordSections label={t("receipt.parts.list")} sections={shown([...opening, ...told])} above={<>{header}{reviewBar}</>} below={saysNothing} />
      </div>
    );
  }
  const drawn = (list: readonly (RecordSectionEntry | false)[]) => shown(list).map(({ key, content }) => <Fragment key={key}>{content}</Fragment>);
  return (
    <Stack gap="md" data-testid="receipt-view">
      {header}
      {drawn(opening)}
      {reviewBar}
      {drawn(told)}
      {saysNothing}
      {drawn(recorded)}
    </Stack>
  );
};
