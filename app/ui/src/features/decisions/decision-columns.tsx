import type { ColumnInput } from "@adapttable/mantine";
import type { LabelsResponse } from "@contracts/drafts";
import { DECISION_STATES } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { Group, Text } from "@mantine/core";
import { DecisionStateBadge, FullView, type OpensDecision, QuickAnswers } from "@shared/decisions/DecisionCard";
import { DecisionLabels } from "@shared/decisions/DecisionLabels";
import { itemWords, type ProjectDecision } from "@shared/decisions/answer";
import { useFormat } from "@shared/format";
import { lineCell, wordsCell } from "@shared/table/cells";
import { useWho } from "@shared/who";
import { useTranslation } from "react-i18next";
import type { DecisionFilters } from "./filters";

/** A record's own words in a cell: two lines of them, the rest on hover. */
const Words = ({ text }: Readonly<{ text: string }>) => (
  <Text size="sm" lineClamp={2} miw={130} title={text}>
    {text}
  </Text>
);

const titleCell = wordsCell((decision: ProjectDecision) => decision.title, 220);
const answerCell = wordsCell((decision: ProjectDecision) => decision.answer);
const shiftCell = (decision: ProjectDecision) => <Words text={decision.shift} />;
const itemCell = (decision: ProjectDecision) => <Words text={itemWords(decision)} />;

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
  readonly labelsOf: (projectId: string) => LabelsResponse;
  readonly showProject: boolean;
  readonly onOpen: OpensDecision;
  readonly onFull: (decision: ProjectDecision) => void;
}

/** The columns of the table of decisions. */
export const useDecisionColumns = ({ shown, state, labelsOf, showProject, onOpen, onFull }: Columns): ColumnInput<ProjectDecision>[] => {
  const { t } = useTranslation(NAMESPACES.decisions);
  const { t: tCommon } = useTranslation();
  const format = useFormat();
  const who = useWho();
  /** Whether a column of the table would hold anything. */
  const someHave = (field: "shift" | "answer"): boolean => shown.some((decision) => decision[field] !== "");
  return [
    {
      key: "title",
      header: t("columns.title"),
      accessor: titleCell,
    },
    { key: "state", header: t("columns.status"), accessor: stateCell },
    { key: "labels", header: t("columns.labels"), accessor: labelsCell(labelsOf) },
    ...(showProject ? [{ key: "projectName", header: t("columns.project") }] : []),
    ...(someHave("shift") ? [{ key: "shift", header: t("columns.shift"), accessor: shiftCell }] : []),
    ...(shown.some((decision) => itemWords(decision) !== "") ? [{ key: "item", header: t("columns.item"), accessor: itemCell }] : []),
    { key: "created", header: t("columns.created"), accessor: lineCell((decision: ProjectDecision) => (decision.created === "" ? "" : format.dateTime(decision.created))) },
    // Open decisions have no answer, so its columns come only with a list that holds answered ones.
    ...(state === DECISION_STATES.open
      ? []
      : [
          ...(someHave("answer") ? [{ key: "answer", header: t("card.answer"), accessor: answerCell }] : []),
          { key: "by", header: t("card.by"), accessor: who },
          { key: "answeredAt", header: t("card.answered"), accessor: lineCell((decision: ProjectDecision) => (decision.answeredAt === "" ? "" : format.dateTime(decision.answeredAt))) },
        ]),
    {
      key: "actions",
      header: tCommon("columns.actions"),
      accessor: actionsCell(onOpen, onFull),
    },
  ];
};
