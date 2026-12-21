import { DECISION_STATES } from "@contracts/plans";
import { FINDING_KINDS, type ShiftDetail } from "@contracts/shifts";
import type { TimelineEvent } from "@contracts/timeline";
import { NAMESPACES } from "@core/constants";
import { Group, Stack, Text } from "@mantine/core";
import type { ProjectDecision } from "@shared/decisions/answer";
import { decisionKey } from "@shared/decisions/answer";
import { DecisionCard, type OpensDecision } from "@shared/decisions/DecisionCard";
import { NoticeLine } from "@shared/decisions/NoticeLine";
import { decisionsQuery, useProjectQuestions, useShiftNotices } from "@shared/decisions/use-open-decisions";
import { useLabels } from "@shared/labels/use-labels";
import { Inlines } from "@shared/markdown/Blocks";
import { parseInline, plainText } from "@shared/markdown/parse";
import { CardGrid, ListCard } from "@shared/table/CardTitle";
import { Section } from "@shared/ui/Section";
import { QueryState } from "@shared/ui/QueryState";
import { StateView } from "@shared/ui/StateView";
import { IconGavel } from "@tabler/icons-react";
import { useQuery } from "@tanstack/react-query";
import { useMemo } from "react";
import { useTranslation } from "react-i18next";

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
  readonly isPending: boolean;
  readonly error: Error | null;
  readonly hasData: boolean;
  readonly refetch: () => void;
}

/** Finds the record of each decision the shift's timeline and summary name; a live, a stopped and a filed shift name theirs alike. */
export const useShiftDecisions = (projectId: string, shift: ShiftDetail | undefined, events: readonly TimelineEvent[]): ShiftDecisions => {
  const read = useQuery(decisionsQuery(projectId));
  const questions = useProjectQuestions(projectId);
  const loaded = read.data !== undefined;
  const findings = shift?.review.findings;
  const { decisions, missing } = useMemo(() => {
    const named = new Map<string, string | null>();
    for (const { decisionId, title } of [...events, ...(findings ?? [])]) if (decisionId !== null && !named.has(decisionId)) named.set(decisionId, title);
    const records = new Map(questions.map((decision) => [decision.id, decision]));
    const found = [...named.keys()].map((id) => records.get(id)).filter((decision) => decision !== undefined);
    const isOpen = (decision: ProjectDecision): boolean => decision.state === DECISION_STATES.open;
    return {
      decisions: [...found.filter(isOpen), ...found.filter((decision) => !isOpen(decision))],
      // Until the records are read, none of them is known to be missing.
      missing: loaded ? [...named].filter(([id]) => !records.has(id)).map(([id, title]) => ({ id, title })) : [],
    };
  }, [events, findings, questions, loaded]);
  return { decisions, missing, isPending: read.isPending, error: read.error, hasData: loaded, refetch: () => void read.refetch() };
};

/** What the watchman noted while the shift ran. Nothing waits on it; nothing shows when it noted nothing. */
export const ShiftNotices = ({ projectId, shift }: Readonly<{ projectId: string; shift: ShiftDetail }>) => {
  const { t } = useTranslation(NAMESPACES.decisions);
  const notices = useShiftNotices(projectId, shift.archive ?? `shifts/${shift.id}`);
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

/** Where a decision came from, read beside the rest of its shift: its item's number and title, or what its record names. */
const itemOf = (shift: ShiftDetail, decision: ProjectDecision): string => {
  const item = shift.items.find((candidate) => candidate.id === decision.item);
  return item === undefined ? decision.item : `${String(item.number)}. ${plainText(parseInline(item.title))}`;
};

interface Props {
  readonly shift: ShiftDetail;
  readonly projectId: string;
  readonly found: ShiftDecisions;
  /** The decisions to show; every one the shift parked when left out. */
  readonly only?: ReadonlySet<string> | undefined;
  readonly empty: string;
  readonly onOpen: OpensDecision;
  readonly onFull: (decision: ProjectDecision) => void;
}

/** A shift's decisions on the project's own decision cards; one whose record is missing says so. */
export const ShiftDecisionCards = ({ shift, projectId, found, only, empty, onOpen, onFull }: Readonly<Props>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const labels = useLabels(projectId);
  const shown = ({ id }: { readonly id: string }): boolean => only?.has(id) ?? true;
  const decisions = found.decisions.filter(shown);
  const missing = found.missing.filter(shown);
  return (
    <QueryState isPending={found.isPending} error={found.error} hasData={found.hasData} onRetry={found.refetch}>
      {decisions.length + missing.length === 0 ? (
        <StateView state={{ kind: "empty", message: empty }} />
      ) : (
        <CardGrid wide>
          {decisions.map((decision) => (
            <ListCard key={decisionKey(decision)} onOpen={() => { onOpen(decision); }}>
              <DecisionCard decision={decision} labels={labels} showProject={false} about={itemOf(shift, decision)} onFull={onFull} onOpen={onOpen} />
            </ListCard>
          ))}
          {missing.map(({ id, title }) => (
            <ListCard key={id} data-testid="decision-missing">
              <Stack gap="xs">
                <Group gap={8} wrap="nowrap" align="flex-start">
                  <IconGavel size={18} color="var(--mantine-color-dimmed)" style={{ flex: "none", marginTop: 2 }} />
                  <Text fw={600} style={{ overflowWrap: "anywhere" }}>
                    <bdi>{title === null ? id : <Inlines inline={parseInline(title)} />}</bdi>
                  </Text>
                </Group>
                <Text size="sm" c="dimmed">{t("decisionMissing")}</Text>
              </Stack>
            </ListCard>
          ))}
        </CardGrid>
      )}
    </QueryState>
  );
};
