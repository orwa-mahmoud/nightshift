import { ACTION_KINDS } from "@contracts/catalog";
import { NAMESPACES } from "@core/constants";
import { Alert, Button, Group, Progress, ScrollArea, Stack, Text } from "@mantine/core";
import { refreshDecisions } from "@shared/decisions/refresh";
import { Inlines } from "@shared/markdown/Blocks";
import { parseInline } from "@shared/markdown/parse";
import { Dialog } from "@shared/ui/Dialog";
import { useFailureText } from "@shared/api/failure";
import { enumOf } from "@shared/catalog/arguments";
import { useAction } from "@shared/catalog/context";
import { useActionClick } from "@shared/catalog/use-action-click";
import { ANSWER_COLOURS, decisionKey, type ProjectDecision } from "@shared/decisions/answer";
import { IconCheck, IconClockPause, IconEyeOff, IconPlayerPlay } from "@tabler/icons-react";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { answerEach, BULK_ANSWERS, type BulkAnswer } from "./answer-each";
import { WALK_ACTIONS } from "./DecisionActions";

const ICONS = { approve: <IconCheck size={14} />, later: <IconClockPause size={14} />, ignore: <IconEyeOff size={14} /> } as const;
const PERCENT = 100;
/** How tall the list of what a bulk answer covers grows before it scrolls. */
const LIST_HEIGHT = 260;

/** What can be done with every open decision the list shows: go through them one by one, or answer them all at once, after a dialog names them. The filters choose them. */
export const BulkAnswerBar = ({ projectId, decisions }: Readonly<{ projectId: string; decisions: readonly ProjectDecision[] }>) => {
  const { t } = useTranslation(NAMESPACES.decisions);
  const { t: tCommon } = useTranslation();
  const queryClient = useQueryClient();
  const failureText = useFailureText();
  const walk = useActionClick(WALK_ACTIONS.start);
  const [asked, setAsked] = useState<BulkAnswer | null>(null);
  const [done, setDone] = useState(0);
  const answering = useMutation({
    mutationFn: async (answer: BulkAnswer) => {
      setDone(0);
      const result = await answerEach(decisions, answer, () => { setDone((count) => count + 1); });
      await Promise.all([...new Set(decisions.map((decision) => decision.projectId))].map((projectId) => refreshDecisions(queryClient, projectId)));
      return result;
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

  const projects = new Set(decisions.map((decision) => decision.projectId));
  const count = decisions.length;
  if (count < 2 && asked === null) return null;
  return (
    <Group gap="xs" data-testid="bulk-answer">
      <Text size="sm">
        {t("bulk.shown", { number: count })}
      </Text>
      <Button size="compact-sm" leftSection={<IconPlayerPlay size={14} />} loading={walk.pending} onClick={() => { walk.send({ projectId, decisionIds: decisions.map(decisionKey) }); }}>
        {t("walk.start")}
      </Button>
      {walk.problem !== null && <Text size="xs" c="red" role="alert">{walk.problem}</Text>}
      {BULK_ANSWERS.map((answer) => (
        <Button key={answer} size="compact-sm" variant="light" color={ANSWER_COLOURS[answer]} leftSection={ICONS[answer]} onClick={() => { answering.reset(); setAsked(answer); }}>
          {t(`bulk.${answer}`)}
        </Button>
      ))}
      <Dialog opened={asked !== null} onClose={() => { if (!answering.isPending) setAsked(null); }} title={asked === null ? "" : t(`bulk.${asked}`)} radius="lg">
        {asked !== null && (
          <Stack gap="md">
            <Text size="sm">{t(`bulk.hints.${asked}`)}</Text>
            <ScrollArea.Autosize mah={LIST_HEIGHT} type="auto" offsetScrollbars="present">
              <Stack gap="xs">
                {decisions.map((decision) => (
                  <Text key={decisionKey(decision)} size="sm" fw={600}>
                    <Inlines inline={parseInline(decision.title)} />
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
      </Dialog>
    </Group>
  );
};
