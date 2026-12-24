import { ACTION_KINDS } from "@contracts/catalog";
import { NAMESPACES } from "@core/constants";
import { enumOf } from "@shared/catalog/arguments";
import { useAction } from "@shared/catalog/context";
import { useActionClick } from "@shared/catalog/use-action-click";
import { decisionKey, type ProjectDecision } from "@shared/decisions/answer";
import { refreshDecisions } from "@shared/decisions/refresh";
import { PageAction } from "@shared/ui/PageActions";
import { StateView } from "@shared/ui/StateView";
import { IconCheck, IconClockPause, IconEyeOff, IconPlayerPlay } from "@tabler/icons-react";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { answerEach, BULK_ANSWERS, type BulkAnswer } from "./answer-each";
import { BulkAnswerDialog } from "./BulkAnswerDialog";
import { WALK_ACTIONS } from "./DecisionActions";

const ICONS = { approve: <IconCheck size={16} />, later: <IconClockPause size={16} />, ignore: <IconEyeOff size={16} /> } as const;

/** One decision has its own buttons; what covers them all is offered from this many. */
const FEWEST_AT_ONCE = 2;

/**
 * What the page's menu offers for every open decision the list shows: go through them one by one, or
 * answer them all at once, after a dialog names them. The filters choose them.
 */
export const BulkAnswerActions = ({ projectId, decisions }: Readonly<{ projectId: string; decisions: readonly ProjectDecision[] }>) => {
  const { t } = useTranslation(NAMESPACES.decisions);
  const queryClient = useQueryClient();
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
  const offered = decisions.length >= FEWEST_AT_ONCE;

  useAction(
    () => ({
      descriptor: {
        key: "decision.answer-shown",
        kind: ACTION_KINDS.write,
        description: "Give every open decision the list shows the same answer: approve each one's default, put each off into a draft of its own (later), or ignore them. Narrow the list with decision.find first.",
        arguments: { type: "object", properties: { answer: { type: "string", enum: enumOf(BULK_ANSWERS), description: "The answer." } }, required: ["answer"], additionalProperties: false },
      },
      isAvailable: () => offered,
      run: async (args) => {
        const { answered, failed } = await answering.mutateAsync(args.answer as BulkAnswer);
        return { answered, failed };
      },
    }),
    [decisions.map((decision) => decision.id).join("|")],
  );

  const covered = t("bulk.shown", { number: decisions.length });
  return (
    <>
      {offered && (
        <>
          <PageAction group={covered} label={t("walk.start")} icon={<IconPlayerPlay size={16} />} onClick={() => { walk.send({ projectId, decisionIds: decisions.map(decisionKey) }); }} />
          {BULK_ANSWERS.map((answer) => (
            <PageAction key={answer} group={covered} label={t(`bulk.${answer}`)} icon={ICONS[answer]} onClick={() => { answering.reset(); setAsked(answer); }} />
          ))}
        </>
      )}
      {walk.problem !== null && <StateView state={{ kind: "failed", message: walk.problem }} />}
      <BulkAnswerDialog
        answer={asked}
        decisions={decisions}
        pending={answering.isPending}
        done={done}
        result={answering.data}
        onClose={() => { setAsked(null); }}
        onConfirm={(answer) => { answering.mutate(answer); }}
      />
    </>
  );
};
