import { ACTION_KINDS } from "@contracts/catalog";
import { NAMESPACES, QUERY_KEYS } from "@core/constants";
import { Alert, Button, Group, Modal, Progress, Stack, Text } from "@mantine/core";
import { reportUnexplained, useFailureText } from "@shared/api/failure";
import { enumOf } from "@shared/catalog/arguments";
import { useAction } from "@shared/catalog/context";
import { type Answer, ANSWER_COLOURS, answerDecision, type ProjectDecision } from "@shared/decisions/answer";
import { IconCheck, IconClockPause, IconEyeOff } from "@tabler/icons-react";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { useTranslation } from "react-i18next";

/** The answers that need no words, so many decisions can take the same one. */
const BULK_ANSWERS = ["approve", "later", "ignore"] as const satisfies readonly Answer[];
type BulkAnswer = (typeof BULK_ANSWERS)[number];
const ICONS = { approve: <IconCheck size={14} />, later: <IconClockPause size={14} />, ignore: <IconEyeOff size={14} /> } as const;
const PERCENT = 100;

/** Answers every open decision the list shows at once: the filters choose them, and a dialog says how many before anything is sent. */
export const BulkAnswerBar = ({ decisions }: Readonly<{ decisions: readonly ProjectDecision[] }>) => {
  const { t } = useTranslation(NAMESPACES.decisions);
  const { t: tCommon } = useTranslation();
  const queryClient = useQueryClient();
  const failureText = useFailureText();
  const [asked, setAsked] = useState<BulkAnswer | null>(null);
  const [done, setDone] = useState(0);
  const answering = useMutation({
    // One after another: each is a record of its own, and one that fails leaves the others answered.
    mutationFn: async (answer: BulkAnswer) => {
      setDone(0);
      const failures: unknown[] = [];
      for (const decision of decisions) {
        try {
          await answerDecision(decision.projectId, decision.id, answer, "", "");
        } catch (error) {
          reportUnexplained(error, `decision.answer:${decision.id}`);
          failures.push(error);
        }
        setDone((count) => count + 1);
      }
      await Promise.all([...new Set(decisions.map((decision) => decision.projectId))].map((projectId) => queryClient.invalidateQueries({ queryKey: QUERY_KEYS.decisions(projectId) })));
      return { answered: decisions.length - failures.length, failed: failures.length, why: failures[0] };
    },
    onSuccess: ({ failed }) => { if (failed === 0) setAsked(null); },
  });

  useAction(
    () => ({
      descriptor: {
        key: "decision.answer-shown",
        kind: ACTION_KINDS.write,
        description: "Give every open decision the list shows the same answer: approve each one's default, put each off into a draft of its own (later), or ignore them. Narrow the list with decision.find first.",
        arguments: { type: "object", properties: { answer: { type: "string", enum: enumOf(BULK_ANSWERS), description: "The answer." } }, required: ["answer"], additionalProperties: false },
      },
      isAvailable: () => decisions.length > 1,
      run: async (args) => {
        const { answered, failed } = await answering.mutateAsync(args.answer as BulkAnswer);
        return { answered, failed };
      },
    }),
    [decisions.map((decision) => decision.id).join("|")],
  );

  const projects = [...new Set(decisions.map((decision) => decision.projectName))];
  const count = decisions.length;
  if (count < 2 && asked === null) return null;
  return (
    <Group gap="xs" data-testid="bulk-answer">
      <Text size="sm" c="dimmed">
        {t("bulk.shown", { number: count })}
      </Text>
      {BULK_ANSWERS.map((answer) => (
        <Button key={answer} size="compact-sm" variant="light" color={ANSWER_COLOURS[answer]} leftSection={ICONS[answer]} onClick={() => { answering.reset(); setAsked(answer); }}>
          {t(`bulk.${answer}`)}
        </Button>
      ))}
      <Modal opened={asked !== null} onClose={() => { if (!answering.isPending) setAsked(null); }} title={asked === null ? "" : t(`bulk.${asked}`)} radius="lg">
        {asked !== null && (
          <Stack gap="md">
            <Text size="sm">{t(`answer.hints.${asked}`)}</Text>
            <Text size="sm" c="dimmed">
              {t("bulk.shown", { number: count })} · {projects.join(", ")}
            </Text>
            {answering.isPending && <Progress value={(done / Math.max(1, count)) * PERCENT} color={ANSWER_COLOURS[asked]} aria-label={t(`bulk.${asked}`)} />}
            {answering.data !== undefined && answering.data.failed > 0 && (
              <Alert color="red" variant="light" role="alert">
                {t("bulk.failed", { number: answering.data.failed })} {failureText(answering.data.why)}
              </Alert>
            )}
            <Group justify="flex-end" gap="xs">
              <Button variant="default" disabled={answering.isPending} onClick={() => { setAsked(null); }}>
                {tCommon("actions.cancel")}
              </Button>
              <Button color={ANSWER_COLOURS[asked]} loading={answering.isPending} onClick={() => { answering.mutate(asked); }}>
                {t(`answer.do.${asked}`)} · {count}
              </Button>
            </Group>
          </Stack>
        )}
      </Modal>
    </Group>
  );
};
