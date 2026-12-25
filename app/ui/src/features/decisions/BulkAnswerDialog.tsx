import { NAMESPACES } from "@core/constants";
import { Alert, Button, Group, Progress, ScrollArea, Stack, Text } from "@mantine/core";
import { useFailureText } from "@shared/api/failure";
import { ANSWER_COLOURS, decisionKey, type ProjectDecision } from "@shared/decisions/answer";
import { InlineText } from "@shared/markdown/InlineText";
import { Dialog } from "@shared/ui/Dialog";
import { useTranslation } from "react-i18next";
import type { answerEach, BulkAnswer } from "./answer-each";

const PERCENT = 100;
/** How tall the list of what a bulk answer covers grows before it scrolls. */
const LIST_HEIGHT = 260;

/** The decisions an answer covers, by title, each with its project when they come from several. */
const CoveredDecisions = ({ decisions }: Readonly<{ decisions: readonly ProjectDecision[] }>) => {
  const projects = new Set(decisions.map((decision) => decision.projectId));
  return (
    <ScrollArea.Autosize mah={LIST_HEIGHT} type="auto" offsetScrollbars="present">
      <Stack gap="xs">
        {decisions.map((decision) => (
          <Text key={decisionKey(decision)} size="sm" fw={600}>
            <InlineText text={decision.title} />
            {projects.size > 1 && (
              <Text span size="xs" c="dimmed" fw={400}>
                {" "}
                · {decision.projectName}
              </Text>
            )}
          </Text>
        ))}
      </Stack>
    </ScrollArea.Autosize>
  );
};

interface Props {
  /** The answer asked about; null while the dialog is closed. */
  readonly answer: BulkAnswer | null;
  readonly decisions: readonly ProjectDecision[];
  /** Whether the answers are on their way, how many are saved, and what they came to. */
  readonly pending: boolean;
  readonly done: number;
  readonly result: Awaited<ReturnType<typeof answerEach>> | undefined;
  readonly onClose: () => void;
  readonly onConfirm: (answer: BulkAnswer) => void;
}

/** Names every decision one answer is about to cover, and gives it once the person agrees. */
export const BulkAnswerDialog = ({ answer, decisions, pending, done, result, onClose, onConfirm }: Readonly<Props>) => {
  const { t } = useTranslation(NAMESPACES.decisions);
  const { t: tCommon } = useTranslation();
  const failureText = useFailureText();
  const count = decisions.length;
  return (
    <Dialog opened={answer !== null} onClose={() => { if (!pending) onClose(); }} title={answer === null ? "" : t(`bulk.${answer}`)} radius="lg">
      {answer !== null && (
        <Stack gap="md">
          <Text size="sm">{t(`bulk.hints.${answer}`)}</Text>
          <CoveredDecisions decisions={decisions} />
          {pending && <Progress value={(done / Math.max(1, count)) * PERCENT} color={ANSWER_COLOURS[answer]} aria-label={t(`bulk.${answer}`)} />}
          {result !== undefined && result.failed > 0 && (
            <Alert color="red" variant="light" role="alert">
              {t("bulk.failed", { number: result.failed })} {failureText(result.why)}
            </Alert>
          )}
          <Group justify="flex-end" gap="xs">
            <Button variant="default" disabled={pending} onClick={onClose}>
              {tCommon("actions.cancel")}
            </Button>
            <Button color={ANSWER_COLOURS[answer]} loading={pending} disabled={count === 0} onClick={() => { onConfirm(answer); }}>
              {t(`answer.do.${answer}`)} · {count}
            </Button>
          </Group>
        </Stack>
      )}
    </Dialog>
  );
};
