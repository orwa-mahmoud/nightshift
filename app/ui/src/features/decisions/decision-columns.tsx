import type { ColumnInput } from "@adapttable/mantine";
import type { LabelsResponse } from "@contracts/drafts";
import { DECISION_STATES } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { Group, Stack, Text } from "@mantine/core";
import { DecisionStateBadge, FullView, type OpensDecision, QuickAnswers } from "@shared/decisions/DecisionCard";
import { DecidedBy, useDecidedBy } from "@shared/decisions/DecidedBy";
import { DecisionLabels } from "@shared/decisions/DecisionLabels";
import { itemWords, type ProjectDecision } from "@shared/decisions/answer";
import { useFormat } from "@shared/format";
import { momentCell, nameCell, wordsCell } from "@shared/table/cells";
import { useWho } from "@shared/who";
import { useTranslation } from "react-i18next";
import { SORT_COLUMNS, type sortValuesOf } from "./decision-order";
import type { DecisionFilters, Sort } from "./filters";

const titleCell = nameCell((decision: ProjectDecision) => decision.title, 180);
const answerCell = wordsCell((decision: ProjectDecision) => decision.answer);

/** Where a decision was met: its project, its shift and its item, each on a line of its own. */
const whereOf = (decision: ProjectDecision, showProject: boolean): readonly string[] => [showProject ? decision.projectName : "", decision.shift, itemWords(decision)].filter((part) => part !== "");
const whereCell = (showProject: boolean) => (decision: ProjectDecision) => (
  <Stack gap={0} miw={130}>
    {whereOf(decision, showProject).map((part, at) => (
      <Text key={part} size="sm" {...(at === 0 ? {} : { c: "dimmed" })} style={{ overflowWrap: "anywhere" }}>{part}</Text>
    ))}
  </Stack>
);

const stateCell = (decision: ProjectDecision) => <DecisionStateBadge decision={decision} />;
const labelsCell = (labelsOf: (projectId: string) => LabelsResponse) => (decision: ProjectDecision) => <DecisionLabels decision={decision} labels={labelsOf(decision.projectId)} />;
const actionsCell = (onOpen: OpensDecision, onFull: (decision: ProjectDecision) => void) => (decision: ProjectDecision) => (
  <Group gap={4} wrap="nowrap">
    <QuickAnswers decision={decision} onOpen={onOpen} oneLine />
    <FullView decision={decision} onFull={onFull} />
  </Group>
);

interface Columns {
  /** The decisions of the whole list, over its groups: a column that would hold nothing is left out. */
  readonly shown: readonly ProjectDecision[];
  readonly state: DecisionFilters["state"];
  /** What each column is sorted by, the same as the page sorts the whole list by. */
  readonly sortValues: ReturnType<typeof sortValuesOf>;
  readonly labelsOf: (projectId: string) => LabelsResponse;
  readonly showProject: boolean;
  readonly onOpen: OpensDecision;
  readonly onFull: (decision: ProjectDecision) => void;
}

/** The columns of the table of decisions. */
export const useDecisionColumns = ({ shown, state, sortValues, labelsOf, showProject, onOpen, onFull }: Columns): ColumnInput<ProjectDecision>[] => {
  const { t } = useTranslation(NAMESPACES.decisions);
  const { t: tCommon } = useTranslation();
  const format = useFormat();
  const who = useWho();
  const decidedBy = useDecidedBy();
  /** Whether a column of the table would hold anything. */
  const someAnswer = shown.some((decision) => decision.answer !== "");
  const saysWho = shown.some((decision) => decidedBy(decision) !== "");
  /** Who decided it, or who answered a record from before that was kept. */
  const byCell = (decision: ProjectDecision) => (decidedBy(decision) === "" ? who(decision) : <DecidedBy decision={decision} />);
  const when = (moment: string): string => (moment === "" ? "" : format.dateTime(moment));
  const createdCell = momentCell((decision: ProjectDecision) => when(decision.created));
  /** When it was written down and, on a line under it, when it was answered, where that is another moment. */
  const datesCell = (decision: ProjectDecision) => (
    <Stack gap={0}>
      {createdCell(decision)}
      {decision.answeredAt !== "" && decision.answeredAt !== decision.created && <Text size="xs" c="dimmed">{t("card.answeredOn", { when: when(decision.answeredAt) })}</Text>}
    </Stack>
  );
  const sortedBy = (sort: Sort) => ({ key: SORT_COLUMNS[sort], sortable: true, sortValue: sortValues[sort] });
  return [
    { ...sortedBy("title"), header: tCommon("columns.name"), accessor: titleCell },
    { ...sortedBy("state"), header: t("columns.status"), accessor: stateCell },
    { ...sortedBy("priority"), header: t("columns.labels"), accessor: labelsCell(labelsOf) },
    ...(shown.some((decision) => whereOf(decision, showProject).length > 0) ? [{ ...sortedBy(showProject ? "project" : "shift"), header: t("columns.where"), accessor: whereCell(showProject) }] : []),
    { ...sortedBy("parked"), header: tCommon("columns.created"), accessor: datesCell },
    ...(saysWho || state !== DECISION_STATES.open ? [{ ...sortedBy("by"), header: saysWho ? t("filters.decidedBy") : t("card.by"), accessor: byCell }] : []),
    // Open decisions have no answer, so its column comes only with a list that holds answered ones.
    ...(state !== DECISION_STATES.open && someAnswer ? [{ ...sortedBy("answer"), header: t("card.answer"), accessor: answerCell }] : []),
    {
      key: "actions",
      header: tCommon("columns.actions"),
      accessor: actionsCell(onOpen, onFull),
    },
  ];
};
