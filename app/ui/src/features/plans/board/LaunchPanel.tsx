import type { BoardDetail } from "@contracts/board";
import { NAMESPACES } from "@core/constants";
import { Alert, Button, Stack, Text } from "@mantine/core";
import { ModelFlag } from "@shared/agents/ModelFlag";
import type { ModelChoice } from "@shared/agents/use-agents";
import { useSeatName } from "@shared/agents/use-seat-name";
import { useFormat } from "@shared/format";
import { usePendingCall } from "@shared/hooks/use-pending-call";
import { withSaved } from "@shared/ui/choices";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { startSeatOfChoice } from "@shared/agents/seat-choice";
import { usePlanInHand } from "../assignments/context";
import { SeatSelect } from "@shared/team/SeatPick";
import { planSeatOf, projectSeatOf, startSeatHint } from "../assignments/start-seat";

import { BoardProblem } from "./BoardProblem";
import { Dispatched } from "./Dispatched";
import type { BoardChanger } from "./use-board";

/**
 * Approval and launch, kept apart: approving the plan launches nothing, and a dispatch starts the
 * plan as it was approved, once, through the plan's Start, on the agent the plan or the project names
 * unless the person picks another. A plan changed since its approval is told before anything acts on
 * the old approval; the shift a dispatch started is linked, or why it failed.
 */
export const LaunchPanel = ({ projectId, board, change, choices }: Readonly<{ projectId: string; board: BoardDetail; change: BoardChanger; choices: readonly ModelChoice[] }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const format = useFormat();
  const nameOf = useSeatName(projectId);
  const { plan, agents } = usePlanInHand();
  const [picked, setPicked] = useState<string | null>(null);
  const approve = usePendingCall("board.approve");
  const dispatch = usePendingCall("board.dispatch");
  const { approved, dispatched, planRevision } = board;
  const moved = approved !== null && planRevision !== null && approved.revision !== planRevision;
  /** This approval started its shift already, and starts no other. */
  const isStarted = approved !== null && dispatched !== null && dispatched.shift !== null && dispatched.revision === approved.revision;
  const planSeat = planSeatOf(plan, agents);
  const projectSeat = projectSeatOf(agents);
  const named = planSeat ?? projectSeat;
  const seat = picked ?? named;
  const approveIt = () => {
    if (planRevision === null) return;
    // An approval answers the refusal of a dispatch made before it.
    void approve.run(() => change({ op: "approve", planRevision }, true)).then((done) => { if (done) dispatch.clear(); });
  };
  const send = () => {
    if (seat === null || planRevision === null) return;
    const { host, model, effort } = startSeatOfChoice(seat);
    void dispatch.run(() => change({ op: "dispatch", planRevision, host, ...(model === undefined ? {} : { model }), ...(effort === undefined ? {} : { effort }) }, true));
  };
  return (
    <Stack gap="sm" data-testid="board-launch">
      <Text size="xs" c="dimmed">{t("board.launch.hint")}</Text>
      {approved === null ? (
        <Text size="sm">{t("board.launch.notApproved")}</Text>
      ) : (
        <Text size="sm" data-testid="board-approved">{t("board.launch.approved", { at: format.dateTime(approved.at) })}</Text>
      )}
      {moved && (
        <Alert color="yellow" variant="light" data-testid="board-changed-scope" title={t("board.launch.movedTitle")}>
          {t("board.launch.moved")}
        </Alert>
      )}
      <Button size="xs" variant="light" style={{ alignSelf: "flex-start" }} disabled={planRevision === null || (approved !== null && !moved)} loading={approve.pending} onClick={approveIt}>
        {t("board.launch.approve")}
      </Button>
      <BoardProblem error={approve.error} />
      {approved !== null && !isStarted && (
        <>
          <Stack gap={4}>
            <SeatSelect
              size="xs"
              label={t("board.launch.seat")}
              description={agents === undefined ? undefined : t(startSeatHint(planSeat, projectSeat))}
              choices={choices}
              lines={withSaved(choices, [named], (value) => nameOf(startSeatOfChoice(value)))}
              value={seat}
              onChange={setPicked}
            />
            <ModelFlag seat={seat === null ? null : startSeatOfChoice(seat)} />
          </Stack>
          <Button size="xs" style={{ alignSelf: "flex-start" }} disabled={seat === null || planRevision === null} loading={dispatch.pending} onClick={send}>
            {t("board.launch.dispatch")}
          </Button>
        </>
      )}
      <BoardProblem error={dispatch.error} />
      {dispatched !== null && <Dispatched projectId={projectId} dispatched={dispatched} />}
    </Stack>
  );
};
