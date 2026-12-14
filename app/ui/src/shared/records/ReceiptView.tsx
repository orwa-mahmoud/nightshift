import type { ItemState, ReceiptDocument, RunDetail, TokenCount } from "@contracts/runs";
import { EVIDENCE_KINDS, FINDING_KINDS, ITEM_STATES, RECEIPT_KINDS } from "@contracts/runs";
import { NAMESPACES } from "@core/constants";
import { Alert, Badge, Button, Group, Paper, SimpleGrid, Stack, Text, Tooltip } from "@mantine/core";
import { RecordSignatures } from "@shared/attestation/RecordSignatures";
import { useFormat } from "@shared/format";
import type { BlockContext } from "@shared/markdown/Blocks";
import { Blocks } from "@shared/markdown/Blocks";
import type { RecordSection } from "@shared/markdown/parse";
import { sectionKey } from "@shared/markdown/parse";
import { modelColourOf, modelNameOf } from "@shared/models/models";
import { IconAlertTriangle, IconChevronLeft, IconChevronRight } from "@tabler/icons-react";
import { useMemo } from "react";
import { useTranslation } from "react-i18next";
import { EvidenceImage } from "./EvidenceImage";
import { GateChecks } from "./GateChecks";
import { useReceiptCommands } from "./api";
import { Fact, RecordPart } from "./RecordPart";
import { linkedPath, MARKDOWN_FILE, receiptImageUrl, recordFileUrl } from "./paths";
import type { ReceiptParts, ReceiptSectionKind, ReceiptSession } from "./receipt-parts";
import { answeredCriteria, RECEIPT_SECTIONS, receiptParts, receiptRelative } from "./receipt-parts";
import { ReviewBar, SectionComments } from "./ReceiptReview";
import { WhatRan } from "./WhatRan";
import { isoOfEpoch } from "@core/time";
import { ReceiptEvidence } from "./ReceiptEvidence";
import { Cards, Criteria, Outputs, StatedChecks, Steps } from "./ReceiptSections";

const PERCENT = 100;

const STATE_COLOURS: Readonly<Record<ItemState, string>> = {
  [ITEM_STATES.open]: "gray",
  [ITEM_STATES.ticked]: "teal",
  [ITEM_STATES.stopped]: "orange",
};

const SECTION_KINDS = new Map<string, ReceiptSectionKind>(Object.entries(RECEIPT_SECTIONS).map(([kind, key]) => [key, kind as ReceiptSectionKind]));

/** A neighbouring receipt the header steps to. */
export interface ReceiptNeighbour {
  readonly id: string;
  readonly label: string;
}

interface Props {
  readonly projectId: string;
  readonly runId: string;
  readonly receipt: ReceiptDocument;
  /** The run the receipt belongs to: its items, its recorded checks and its evidence files. */
  readonly run: RunDetail | null;
  readonly previous?: ReceiptNeighbour | null;
  readonly next?: ReceiptNeighbour | null;
  /** Opens another receipt of the run, where the view can. */
  readonly onOpenReceipt?: ((receiptId: string) => void) | undefined;
}

const folderOf = (path: string): string => path.slice(0, Math.max(path.lastIndexOf("/"), 0));

/** The tokens of an item as five bars on one scale, each with its figure. */
const TokenChart = ({ tokens }: Readonly<{ tokens: TokenCount }>) => {
  const { t } = useTranslation(NAMESPACES.runs);
  const format = useFormat();
  const rows = [
    ["input", tokens.input],
    ["cacheWrite", tokens.cacheWrite],
    ["cacheRead", tokens.cacheRead],
    ["output", tokens.output],
    ["reasoning", tokens.reasoning],
  ] as const;
  const most = Math.max(1, ...rows.map(([, amount]) => amount));
  const label = (name: (typeof rows)[number][0]): string => t(`receipt.tokens.${name}`);
  return (
    <Stack gap={3} data-testid="receipt-tokens" role="img" aria-label={rows.map(([name, amount]) => `${label(name)} ${format.number(amount)}`).join(", ")}>
      {rows.map(([name, amount]) => (
        <Group key={name} gap="xs" wrap="nowrap" aria-hidden>
          <Text size="xs" c="dimmed" w={92} style={{ flex: "none" }}>
            {label(name)}
          </Text>
          <div style={{ flex: 1, height: 6, borderRadius: 3, background: "color-mix(in srgb, var(--mantine-primary-color-filled) 10%, transparent)" }}>
            <div style={{ width: `${String((amount / most) * PERCENT)}%`, height: "100%", borderRadius: 3, background: "var(--mantine-primary-color-filled)" }} />
          </div>
          <Text size="xs" w={56} ta="end" style={{ flex: "none", fontVariantNumeric: "tabular-nums" }}>
            {format.compact(amount)}
          </Text>
        </Group>
      ))}
    </Stack>
  );
};

/** The receipt's header: which item it is, how it stands, when and how long, who worked it and what it spent. */
const Header = ({ parts, projectId, receipt, run, previous, next, onOpenReceipt }: Readonly<{ parts: ReceiptParts } & Pick<Props, "projectId" | "receipt" | "run" | "previous" | "next" | "onOpenReceipt">>) => {
  const { t } = useTranslation(NAMESPACES.runs);
  const { t: tAgents } = useTranslation(NAMESPACES.agents);
  const format = useFormat();
  const item = run?.items.find((candidate) => candidate.id === receipt.itemId);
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
        <SimpleGrid cols={{ base: 1, sm: 2 }} spacing="md">
          <Stack gap="xs">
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
            {workers.length > 0 && (
              <Fact label={t("receipt.workers")}>
                {workers.map(worker).join(", ")}
              </Fact>
            )}
          </Stack>
          {parts.tokens !== null && <TokenChart tokens={parts.tokens} />}
        </SimpleGrid>
        {(previous != null || next != null) && onOpenReceipt !== undefined && (
          <Group justify="space-between" gap="xs" wrap="nowrap">
            {previous == null ? <span /> : (
              <Button variant="subtle" size="compact-xs" leftSection={<IconChevronLeft size={14} className="mantine-rotate-rtl" />} onClick={() => { onOpenReceipt(previous.id); }} title={previous.label} maw="48%">
                <Text span size="xs" truncate>{t("receipt.previous", { label: previous.label })}</Text>
              </Button>
            )}
            {next == null ? <span /> : (
              <Button variant="subtle" size="compact-xs" rightSection={<IconChevronRight size={14} className="mantine-rotate-rtl" />} onClick={() => { onOpenReceipt(next.id); }} title={next.label} maw="48%">
                <Text span size="xs" truncate>{t("receipt.next", { label: next.label })}</Text>
              </Button>
            )}
          </Group>
        )}
      </Stack>
    </Paper>
  );
};

/** The receipt's sessions on one bar, each placed by when it ran and coloured by its model. */
const SessionsBar = ({ sessions }: Readonly<{ sessions: readonly ReceiptSession[] }>) => {
  const { t } = useTranslation(NAMESPACES.runs);
  const { t: tAgents } = useTranslation(NAMESPACES.agents);
  const format = useFormat();
  const from = Math.min(...sessions.map((session) => session.start));
  const to = Math.max(...sessions.map((session) => session.end));
  const span = Math.max(1, to - from);
  const between = (start: number, end: number) => format.range(isoOfEpoch(start), isoOfEpoch(end));
  const who = (session: ReceiptSession) =>
    [session.host === null ? null : tAgents(`hosts.${session.host}`, { defaultValue: session.host }), modelNameOf(session.model ?? "") ?? t("modelNotRecorded")].filter((part) => part !== null).join(" · ");
  const pausedText = (session: ReceiptSession): string => {
    const reason = session.pauseReason === null ? "" : ` (${session.pauseReason})`;
    return ` · ${t("receipt.paused", { time: format.duration(session.pausedSeconds) })}${reason}`;
  };
  const endedText = (session: ReceiptSession): string => {
    const how = t(`receipt.ended.${session.ended}`, { defaultValue: session.ended.replaceAll("-", " ") });
    return ` · ${how}`;
  };
  return (
    <Stack gap="xs" data-testid="receipt-sessions">
      <div style={{ position: "relative", height: 14, borderRadius: 7, background: "color-mix(in srgb, var(--mantine-primary-color-filled) 10%, transparent)" }} dir="ltr">
        {sessions.map((session) => (
          <Tooltip key={session.id} label={`${who(session)} · ${format.duration(session.workingSeconds)}`}>
            <div
              data-testid="receipt-session"
              style={{
                position: "absolute",
                insetBlock: 0,
                left: `${String(((session.start - from) / span) * PERCENT)}%`,
                width: `${String(Math.max(1, ((session.end - session.start) / span) * PERCENT))}%`,
                borderRadius: 7,
                background: modelColourOf(session.model ?? ""),
              }}
            />
          </Tooltip>
        ))}
      </div>
      <Stack gap={2} component="ol" m={0} p={0} style={{ listStyle: "none" }}>
        {sessions.map((session) => (
          <Group key={session.id} component="li" gap="xs" wrap="nowrap">
            <span style={{ width: 8, height: 8, borderRadius: "50%", flex: "none", background: modelColourOf(session.model ?? "") }} />
            <Text size="xs" style={{ overflowWrap: "anywhere" }}>
              {between(session.start, session.end)} · {who(session)} · {t("receipt.worked", { time: format.duration(session.workingSeconds) })}
              {session.pausedSeconds > 0 && pausedText(session)}
              {session.ended !== "" && endedText(session)}
            </Text>
          </Group>
        ))}
      </Stack>
    </Stack>
  );
};

/** Where a receipt's pictures and links come from: its run's files, its sibling receipts, or the record file a link names. */
interface ReceiptPlace {
  readonly projectId: string;
  readonly runId: string;
  readonly folder: string;
  readonly receiptIds: ReadonlySet<string>;
  readonly onOpenReceipt: Props["onOpenReceipt"];
}

/** How a receipt's text draws its pictures and where its links lead: a sibling receipt opens in the view, another Markdown file of the run opens as a file. */
const receiptContext = ({ projectId, runId, folder, receiptIds, onOpenReceipt }: ReceiptPlace): BlockContext => ({
  softBreaks: true,
  image: (src, alt) => <EvidenceImage src={receiptImageUrl(projectId, runId, receiptRelative(src))} label={alt} fileName={receiptRelative(src)} />,
  link: (href) => {
    const path = receiptRelative(href);
    if (!MARKDOWN_FILE.test(path)) return null;
    const sibling = path.replace(MARKDOWN_FILE, "");
    if (onOpenReceipt !== undefined && receiptIds.has(sibling)) return { onClick: () => { onOpenReceipt(sibling); } };
    const named = linkedPath(`${folder}/`, path);
    return named === null ? null : { href: recordFileUrl(projectId, named) };
  },
});

/**
 * One item's receipt, laid out by its parts: a header card, then its sections in the order it
 * writes them, each drawn for what it is. A section the app does not know shows as its text.
 */
export const ReceiptView = ({ projectId, runId, receipt, run, previous = null, next = null, onOpenReceipt }: Readonly<Props>) => {
  const { t } = useTranslation(NAMESPACES.runs);
  const parts = useMemo(() => receiptParts(receipt.markdown), [receipt.markdown]);
  const folder = folderOf(receipt.path);
  const evidencePaths = useMemo(() => new Set((run?.evidence ?? []).filter((entry) => entry.kind === EVIDENCE_KINDS.file).map((entry) => entry.path)), [run]);
  const receiptIds = useMemo(() => new Set((run?.receipts ?? []).map((entry) => entry.id)), [run]);
  const context = useMemo(() => receiptContext({ projectId, runId, folder, receiptIds, onOpenReceipt }), [projectId, runId, folder, receiptIds, onOpenReceipt]);
  const commands = useReceiptCommands(projectId, runId, receipt.id).data;
  const checks = (run?.checks ?? []).filter((check) => receipt.itemId !== null && check.itemId === receipt.itemId);
  const unverified = run?.review.findings.some((finding) => finding.kind === FINDING_KINDS.unverified && finding.receiptId === receipt.id) ?? false;
  const gates = checks.length > 0 && (
    <RecordPart key="gates" title={t("receipt.parts.gates")} part="gates">
      <GateChecks checks={checks} />
    </RecordPart>
  );
  // What the item promised comes first: its criteria from the punch list, each with the receipt's answer.
  const promised = run?.items.find((item) => receipt.itemId !== null && item.id === receipt.itemId)?.criteria ?? [];
  const answered = answeredCriteria(promised, parts.sections.find((section) => SECTION_KINDS.get(sectionKey(section.heading)) === "criteria")?.blocks ?? []);
  // What a person said about this receipt, and what they decided. A filed run's records are closed.
  const item = run?.items.find((candidate) => receipt.itemId !== null && candidate.id === receipt.itemId) ?? null;
  const review = run?.reviews.find((candidate) => candidate.receiptId === receipt.id) ?? null;
  const reviewable = receipt.kind === RECEIPT_KINDS.receipt && item !== null;
  const canWrite = reviewable && run?.archive === null;
  const target = { projectId, runId, receiptId: receipt.id };
  const hasChecksSection = parts.sections.some((section) => SECTION_KINDS.get(sectionKey(section.heading)) === "checks");

  const draw = (section: RecordSection, index: number) => {
    const kind = SECTION_KINDS.get(sectionKey(section.heading));
    const key = `${String(index)}-${section.heading}`;
    switch (kind) {
      case "criteria":
        // Drawn first, above everything the receipt says.
        return null;
      case "checks":
        return [
          <RecordPart key={key} title={section.heading} part="checks">
            <StatedChecks blocks={section.blocks} context={context} />
          </RecordPart>,
          gates,
        ];
      case "notVerified":
        return unverified ? (
          <Alert key={key} color="yellow" variant="light" icon={<IconAlertTriangle size={16} />} title={section.heading} data-part="notVerified" role="note">
            <Blocks blocks={section.blocks} context={context} />
          </Alert>
        ) : (
          <RecordPart key={key} title={section.heading} part="notVerified">
            <Blocks blocks={section.blocks} context={context} />
          </RecordPart>
        );
      case "evidence":
        return (
          <RecordPart key={key} title={section.heading} part="evidence">
            <ReceiptEvidence blocks={section.blocks} context={context} projectId={projectId} runId={runId} hasFile={(path) => evidencePaths.has(`${folder}/${path}`)} />
          </RecordPart>
        );
      case "steps":
        return (
          <RecordPart key={key} title={section.heading} part="steps">
            <Steps blocks={section.blocks} context={context} />
          </RecordPart>
        );
      case "outputs":
        return (
          <RecordPart key={key} title={section.heading} part="outputs">
            <Outputs blocks={section.blocks} context={context} />
          </RecordPart>
        );
      case "parked":
        return (
          <RecordPart key={key} title={section.heading} part="parked">
            <Cards blocks={section.blocks} context={context} />
          </RecordPart>
        );
      case "delivered":
      case "approach":
      case "rejected":
      case "database":
        return (
          <RecordPart key={key} title={section.heading} part={kind}>
            <Blocks blocks={section.blocks} context={context} />
          </RecordPart>
        );
      case undefined:
        return (
          <RecordPart key={key} title={section.heading} part="text">
            <Blocks blocks={section.blocks} context={context} />
          </RecordPart>
        );
    }
  };

  return (
    <Stack gap="md" data-testid="receipt-view">
      <Header parts={parts} projectId={projectId} receipt={receipt} run={run} previous={previous} next={next} onOpenReceipt={onOpenReceipt} />
      {answered.length > 0 && (
        <RecordPart title={t("receipt.parts.criteria")} part="criteria">
          <Criteria criteria={answered} context={context} />
        </RecordPart>
      )}
      {parts.lead.length > 0 && (
        <RecordPart title={t("receipt.parts.summary")} part="summary">
          <Blocks blocks={parts.lead} context={context} />
        </RecordPart>
      )}
      {reviewable && item.state === ITEM_STATES.ticked && <ReviewBar target={target} review={review} canWrite={canWrite} />}
      {!hasChecksSection && gates}
      {parts.sections.flatMap((section, index) => {
        const drawn = draw(section, index);
        // The criteria are drawn above; what is said about them sits with the rest.
        if (drawn === null || !reviewable) return [drawn];
        return [drawn, <SectionComments key={`comments-${String(index)}`} target={target} heading={section.heading} review={review} canWrite={canWrite} />];
      })}
      {commands !== undefined && commands.groups.length > 0 ? (
        <RecordPart title={t("receipt.parts.ran")} part="ran">
          <WhatRan projectId={projectId} runId={runId} commands={commands} />
        </RecordPart>
      ) : (
        parts.ran !== null && (
          <RecordPart title={t("receipt.parts.ran")} part="ran">
            <Blocks blocks={parts.ran.blocks} context={context} />
          </RecordPart>
        )
      )}
      {parts.sessions.length > 0 && (
        <RecordPart title={t("receipt.parts.sessions")} part="sessions">
          <SessionsBar sessions={parts.sessions} />
        </RecordPart>
      )}
    </Stack>
  );
};
