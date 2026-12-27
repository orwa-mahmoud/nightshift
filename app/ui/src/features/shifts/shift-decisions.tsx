import type { ColumnInput } from "@adapttable/mantine";
import { DECISION_STATES } from "@contracts/plans";
import { FINDING_KINDS, type ShiftDetail } from "@contracts/shifts";
import type { TimelineEvent } from "@contracts/timeline";
import { NAMESPACES } from "@core/constants";
import { Group, Stack, Text } from "@mantine/core";
import type { ProjectDecision } from "@shared/decisions/answer";
import { decisionKey, itemName, itemWords } from "@shared/decisions/answer";
import { DecisionCard, DecisionStateBadge, FullView, type OpensDecision, QuickAnswers } from "@shared/decisions/DecisionCard";
import { DecisionLabels } from "@shared/decisions/DecisionLabels";
import { NoticeLine } from "@shared/decisions/NoticeLine";
import { decisionsQuery, useProjectQuestions, useShiftNotices } from "@shared/decisions/use-open-decisions";
import { useFormat } from "@shared/format";
import { priorityRank, useLabels } from "@shared/labels/use-labels";
import { InlineText } from "@shared/markdown/InlineText";
import { CatalogTable } from "@shared/table/CatalogTable";
import { CardGrid, ListCard } from "@shared/table/CardTitle";
import { momentCell, NAME_WIDTH, wordsCell } from "@shared/table/cells";
import { Section } from "@shared/ui/Section";
import { QueryState } from "@shared/ui/QueryState";
import { StateView } from "@shared/ui/StateView";
import { useWho } from "@shared/who";
import { IconGavel } from "@tabler/icons-react";
import { useQuery } from "@tanstack/react-query";
import { type ReactNode, useMemo } from "react";
import { useTranslation } from "react-i18next";
import type { ListView } from "./list-view";
import { movedDecisions, movedPath } from "./moved-work";

/** A decision the shift's own records name whose own record is not there to read. */
interface MissingDecision {
  readonly id: string;
  /** What the shift's records call it; null when they give no title. */
  readonly title: string | null;
}

/** The decisions a shift parked, as the project's records hold them now. */
export interface ShiftDecisions {
  /** Open ones first, each group in the order it was parked. */
  readonly decisions: readonly ProjectDecision[];
  readonly missing: readonly MissingDecision[];
  /** The link to each one that moved to the project and still waits there for its answer, by the decision's id. */
  readonly moved: ReadonlyMap<string, string>;
  readonly isPending: boolean;
  readonly error: Error | null;
  readonly hasData: boolean;
  readonly refetch: () => void;
}

/** Finds the record of each decision the shift's timeline and summary name or it left to its project; a live, a stopped and a filed shift name theirs alike. */
export const useShiftDecisions = (projectId: string, shift: ShiftDetail | undefined, events: readonly TimelineEvent[]): ShiftDecisions => {
  const read = useQuery(decisionsQuery(projectId));
  const questions = useProjectQuestions(projectId);
  const loaded = read.data !== undefined;
  const findings = shift?.review.findings;
  const left = useMemo(() => movedDecisions({ carried: shift?.carried ?? [] }), [shift?.carried]);
  const { decisions, missing, moved } = useMemo(() => {
    const named = new Map<string, string | null>();
    for (const { decisionId, title } of [...events, ...(findings ?? [])]) if (decisionId !== null && !named.has(decisionId)) named.set(decisionId, title);
    // Once answered, one that moved is named by nothing else.
    for (const [id, { title }] of left) if (!named.has(id)) named.set(id, title);
    const records = new Map(questions.map((decision) => [decision.id, decision]));
    const found = [...named.keys()].map((id) => records.get(id)).filter((decision) => decision !== undefined);
    const isOpen = (decision: ProjectDecision): boolean => decision.state === DECISION_STATES.open;
    return {
      decisions: [...found.filter(isOpen), ...found.filter((decision) => !isOpen(decision))],
      // Until the records are read, none of them is known to be missing.
      missing: loaded ? [...named].filter(([id]) => !records.has(id)).map(([id, title]) => ({ id, title })) : [],
      moved: new Map(found.filter(isOpen).flatMap(({ id }) => {
        const record = left.get(id);
        return record === undefined ? [] : [[id, movedPath(projectId, record)] as const];
      })),
    };
  }, [events, findings, left, questions, loaded, projectId]);
  return { decisions, missing, moved, isPending: read.isPending, error: read.error, hasData: loaded, refetch: () => void read.refetch() };
};

/** What the watchman noted while the shift ran. Nothing waits on it; nothing shows when it noted nothing. */
export const ShiftNotices = ({ projectId, shift }: Readonly<{ projectId: string; shift: ShiftDetail }>) => {
  const { t } = useTranslation(NAMESPACES.decisions);
  const notices = useShiftNotices(projectId, shift);
  if (notices.length === 0) return null;
  return (
    <Section title={t("notices")}>
      <Stack gap="sm">
        {notices.map((notice) => <NoticeLine key={notice.id} notice={notice} where={[]} />)}
      </Stack>
    </Section>
  );
};

/** The ids of the decisions a shift's summary says wait for an answer. */
export const waitingIn = (shift: ShiftDetail): ReadonlySet<string> =>
  new Set(shift.review.findings.flatMap((finding) => (finding.kind === FINDING_KINDS.needsDecision && finding.decisionId !== null ? [finding.decisionId] : [])));

interface Props {
  readonly projectId: string;
  readonly found: ShiftDecisions;
  /** The decisions to show; every one the shift parked when left out. */
  readonly only?: ReadonlySet<string> | undefined;
  readonly empty: string;
  readonly onOpen: OpensDecision;
  readonly onFull: (decision: ProjectDecision) => void;
  /** Cards or a table, when the page chooses; left out, the list stays cards. */
  readonly layout?: ListView | undefined;
  /** Keeps the layout the person picks in the list. */
  readonly onLayout?: ((view: string) => void) | undefined;
}

/** One row of a shift's decisions: a record that is there, or one the shift names whose record is not. */
type DecisionRow =
  | { readonly key: string; readonly kind: "decision"; readonly decision: ProjectDecision }
  | { readonly key: string; readonly kind: "missing"; readonly id: string; readonly title: string | null };

/** A decision whose record is not there to read. */
const MissingDecision = ({ title }: Readonly<{ title: string | null }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  return (
    <Stack gap="xs" data-testid="decision-missing">
      <Group gap={8} wrap="nowrap" align="flex-start">
        <IconGavel size={18} color="var(--mantine-color-dimmed)" style={{ flex: "none", marginTop: 2 }} />
        <Text fw={600} style={{ overflowWrap: "anywhere" }}>
          {title === null ? t("floor.decision") : <InlineText text={title} />}
        </Text>
      </Group>
      <Text size="sm" c="dimmed">{t("decisionMissing")}</Text>
    </Stack>
  );
};

/** A decision's state in the table. */
const stateCell = (missing: string) => (row: DecisionRow): ReactNode => (row.kind === "decision" ? <DecisionStateBadge decision={row.decision} /> : missing);

/** A decision's labels in the table. */
const labelsCell = (labels: ReturnType<typeof useLabels>) => (row: DecisionRow): ReactNode => (row.kind === "decision" ? <DecisionLabels decision={row.decision} labels={labels} /> : null);

/** What a person can do with a decision, in the table. */
const actionsCell = ({ onOpen, onFull }: Readonly<Pick<Props, "onOpen" | "onFull">>) => (row: DecisionRow): ReactNode =>
  row.kind === "decision" ? (
    <Group gap={4} wrap="nowrap">
      <QuickAnswers decision={row.decision} onOpen={onOpen} oneLine />
      <FullView decision={row.decision} onFull={onFull} />
    </Group>
  ) : null;

/** A shift's decisions on the project's own decision cards, or as a table; one whose record is missing says so. */
export const ShiftDecisionCards = ({ projectId, found, only, empty, onOpen, onFull, layout, onLayout }: Readonly<Props>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const { t: tDecisions } = useTranslation(NAMESPACES.decisions);
  const { t: tCommon } = useTranslation();
  const format = useFormat();
  const who = useWho();
  const labels = useLabels(projectId);
  const shown = ({ id }: { readonly id: string }): boolean => only?.has(id) ?? true;
  const decisions = found.decisions.filter(shown);
  const missing = found.missing.filter(shown);
  const rows = useMemo<DecisionRow[]>(
    () => [
      ...decisions.map((decision) => ({ key: decisionKey(decision), kind: "decision" as const, decision })),
      ...missing.map(({ id, title }) => ({ key: id, kind: "missing" as const, id, title })),
    ],
    [decisions, missing],
  );
  const columns = useMemo<ColumnInput<DecisionRow>[]>(
    () => [
      {
        key: "title",
        header: tDecisions("columns.title"),
        sortable: true,
        sortValue: (row) => (row.kind === "decision" ? row.decision.title : (row.title ?? null)),
        accessor: (row) => (row.kind === "decision" ? wordsCell((one: DecisionRow) => (one.kind === "decision" ? one.decision.title : (one.title ?? "")), NAME_WIDTH)(row) : (row.title ?? t("floor.decision"))),
      },
      {
        key: "state",
        header: tDecisions("columns.status"),
        sortable: true,
        sortValue: (row) => (row.kind === "decision" ? row.decision.state : null),
        accessor: stateCell(t("decisionMissing")),
      },
      { key: "labels", header: tDecisions("columns.labels"), sortable: true, sortValue: (row) => (row.kind === "decision" ? priorityRank(labels.priorities, row.decision.priority) : null), accessor: labelsCell(labels) },
      {
        key: "item",
        header: tDecisions("columns.item"),
        sortable: true,
        sortValue: (row) => (row.kind === "decision" ? itemWords(row.decision) || null : null),
        accessor: wordsCell((row: DecisionRow) => (row.kind === "decision" ? itemWords(row.decision) : "")),
      },
      {
        key: "created",
        header: tDecisions("columns.created"),
        sortable: true,
        sortValue: (row) => (row.kind === "decision" ? row.decision.created || null : null),
        accessor: momentCell((row: DecisionRow) => (row.kind === "decision" && row.decision.created !== "" ? format.dateTime(row.decision.created) : "")),
      },
      {
        key: "answer",
        header: tDecisions("card.answer"),
        sortable: true,
        sortValue: (row) => (row.kind === "decision" ? row.decision.answer || null : null),
        accessor: wordsCell((row: DecisionRow) => (row.kind === "decision" ? row.decision.answer : "")),
      },
      { key: "by", header: tDecisions("card.by"), sortable: true, sortValue: (row) => (row.kind === "decision" ? who(row.decision) || null : null), accessor: (row) => (row.kind === "decision" ? who(row.decision) : "") },
      {
        key: "answeredAt",
        header: tDecisions("card.answered"),
        sortable: true,
        sortValue: (row) => (row.kind === "decision" ? row.decision.answeredAt || null : null),
        accessor: momentCell((row: DecisionRow) => (row.kind === "decision" && row.decision.answeredAt !== "" ? format.dateTime(row.decision.answeredAt) : "")),
      },
      {
        key: "actions",
        header: tCommon("columns.actions"),
        accessor: actionsCell({ onOpen, onFull }),
      },
    ],
    [format, labels, onFull, onOpen, t, tCommon, tDecisions, who],
  );
  const card = (row: DecisionRow) =>
    row.kind === "decision" ? (
      <DecisionCard decision={row.decision} labels={labels} showProject={false} about={itemName(row.decision)} movedTo={found.moved.get(row.decision.id)} onFull={onFull} onOpen={onOpen} />
    ) : (
      <MissingDecision title={row.title} />
    );
  const list =
    layout === undefined ? (
      <CardGrid wide>
        {rows.map((row) =>
          row.kind === "decision" ? (
            <ListCard key={row.key} onOpen={() => { onOpen(row.decision); }}>
              {card(row)}
            </ListCard>
          ) : (
            <ListCard key={row.key}>
              {card(row)}
            </ListCard>
          ),
        )}
      </CardGrid>
    ) : (
      <CatalogTable<DecisionRow>
        tableId={`shift-decisions-${projectId}`}
        label={t("tabs.decisions")}
        rows={rows}
        rowKey={(row) => row.key}
        onRowClick={(row) => {
          if (row.kind === "decision") onOpen(row.decision);
        }}
        columns={columns}
        card={card}
        toolsIn="list"
        layout={layout}
        {...(onLayout === undefined ? {} : { onLayout })}
      />
    );
  return (
    <QueryState isPending={found.isPending} error={found.error} hasData={found.hasData} onRetry={found.refetch}>
      {rows.length === 0 ? <StateView state={{ kind: "empty", message: empty }} /> : list}
    </QueryState>
  );
};
