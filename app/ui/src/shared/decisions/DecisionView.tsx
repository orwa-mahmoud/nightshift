import { NAMESPACES } from "@core/constants";
import { Badge, Group, Paper, SimpleGrid, Stack, Text } from "@mantine/core";
import { useFormat } from "@shared/format";
import { Blocks, Inlines } from "@shared/markdown/Blocks";
import type { Block, Inline } from "@shared/markdown/parse";
import { parseBlocks, parseInline } from "@shared/markdown/parse";
import { Fact, RecordPart } from "@shared/records/RecordPart";
import type { RecordEntry, ReaderSurface } from "@shared/records/RecordReader";
import { READER_SURFACES, RecordReader } from "@shared/records/RecordReader";
import { useMemo } from "react";
import { useTranslation } from "react-i18next";
import { DECISION_STATES } from "@contracts/plans";
import { AnswerForm, decisionKey, type ProjectDecision, STATE_COLOURS } from "./answer";

/** A line a decision writes as `**Label:** text`: its default, how to undo it, any other choice it names. */
const OPTION = /^\*\*([^*:\n]+):\*\*(.*)$/;

/** A decision's text taken apart: the question, and each option it names. */
export interface DecisionParts {
  readonly question: readonly Block[];
  readonly options: readonly { readonly label: string; readonly text: readonly Inline[] }[];
}

export const decisionParts = (text: string): DecisionParts => {
  const question: string[] = [];
  const options: { label: string; text: readonly Inline[] }[] = [];
  for (const line of text.replaceAll("\r\n", "\n").split("\n")) {
    const option = OPTION.exec(line.trim());
    if (option === null) question.push(line);
    else options.push({ label: (option[1] ?? "").trim(), text: parseInline((option[2] ?? "").trimStart()) });
  }
  return { question: parseBlocks(question.join("\n")), options };
};

/**
 * One decision as a card: where it was parked and when, its question, each option it names, and
 * its answer. An open one carries the controls that answer it.
 */
export const DecisionView = ({ decision, onAnswered }: Readonly<{ decision: ProjectDecision; onAnswered: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.decisions);
  const format = useFormat();
  const parts = useMemo(() => decisionParts(decision.text), [decision.text]);
  const open = decision.state === DECISION_STATES.open && !decision.notice;
  return (
    <Stack gap="md" data-testid="decision-view">
      <Paper withBorder radius="md" p="md" component="header" data-part="header">
        <Stack gap="sm">
          <Group justify="space-between" wrap="nowrap" align="flex-start">
            <Text fw={600} style={{ overflowWrap: "anywhere" }}>
              {decision.title}
            </Text>
            <Badge variant="light" color={STATE_COLOURS[decision.state]} style={{ flex: "none" }} data-testid="decision-status">
              {t(`state.${decision.state}`)}
            </Badge>
          </Group>
          <SimpleGrid cols={{ base: 1, sm: 2 }} spacing="sm">
            <Fact label={t("columns.project")}>{decision.projectName}</Fact>
            {decision.run !== "" && <Fact label={t("columns.run")}>{decision.run}</Fact>}
            {decision.item !== "" && <Fact label={t("columns.item")}>{decision.item}</Fact>}
            {decision.created !== "" && <Fact label={t("columns.created")}>{format.dateTime(decision.created)}</Fact>}
          </SimpleGrid>
        </Stack>
      </Paper>
      {parts.question.length > 0 && (
        <RecordPart title={t("card.question")} part="question">
          <div data-testid="decision-text">
            <Blocks blocks={parts.question} />
          </div>
        </RecordPart>
      )}
      {parts.options.length > 0 && (
        <RecordPart title={t("card.options")} part="options">
          <SimpleGrid cols={{ base: 1, sm: parts.options.length > 1 ? 2 : 1 }} spacing="sm">
            {parts.options.map((option) => (
              <Paper key={option.label} withBorder radius="md" p="sm" data-testid="decision-option">
                <Fact label={option.label}>
                  <Inlines inline={option.text} />
                </Fact>
              </Paper>
            ))}
          </SimpleGrid>
        </RecordPart>
      )}
      <RecordPart title={t("card.answer")} part="answer">
        {open ? (
          <AnswerForm key={decisionKey(decision)} decision={decision} onAnswered={onAnswered} />
        ) : (
          <SimpleGrid cols={{ base: 1, sm: 2 }} spacing="sm">
            <Fact label={t("columns.status")}>{t(`state.${decision.state}`)}</Fact>
            {decision.by !== "" && <Fact label={t("card.by")}>{decision.by}</Fact>}
            <Fact label={t("card.answered")}>{decision.answeredAt === "" ? t("card.answeredUnknown") : format.dateTime(decision.answeredAt)}</Fact>
            {decision.answer !== "" && <Fact label={t("card.said")}>{decision.answer}</Fact>}
          </SimpleGrid>
        )}
      </RecordPart>
    </Stack>
  );
};

/** One decision as an entry of the reader. In full view, answering it opens `next`; otherwise it closes the reader. */
const decisionEntry = (decision: ProjectDecision, next: ProjectDecision | undefined, onOpen: (key: string | null) => void): RecordEntry => ({
  key: decisionKey(decision),
  title: decision.title,
  filePath: decision.path,
  render: ({ full }) => <DecisionView decision={decision} onAnswered={() => { onOpen(full && next !== undefined ? decisionKey(next) : null); }} />,
});

/**
 * The decisions of a list, one open at a time: a dialog over the page, or filling the screen.
 * In full view an answered decision gives way to the next one, so a run of them is answered
 * without leaving it.
 */
export const DecisionReader = ({
  decisions,
  openKey,
  onOpen,
  surface = READER_SURFACES.dialog,
}: Readonly<{ decisions: readonly ProjectDecision[]; openKey: string | null; onOpen: (key: string | null) => void; surface?: ReaderSurface }>) => {
  const opened = decisions.find((decision) => decisionKey(decision) === openKey);
  const entries = useMemo<readonly RecordEntry[]>(() => decisions.map((decision, index) => decisionEntry(decision, decisions[index + 1] ?? decisions[index - 1], onOpen)), [decisions, onOpen]);
  return <RecordReader projectId={opened?.projectId ?? ""} entries={entries} openKey={openKey} onOpen={onOpen} surface={surface} />;
};
