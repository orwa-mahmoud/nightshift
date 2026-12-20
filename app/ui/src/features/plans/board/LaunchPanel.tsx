import type { BoardDetail } from "@contracts/board";
import { NAMESPACES } from "@core/constants";
import { Alert, Anchor, Button, Group, Select, Stack, Text } from "@mantine/core";
import { useFormat } from "@shared/format";
import { usePlans } from "@shared/plans/use-plans";
import { projectShiftPath } from "@shared/project-tabs";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";
import { schedulePlanPath } from "@shared/schedules/paths";
import { startSeatOfChoice } from "../api";

import { BoardProblem } from "./BoardProblem";
import type { BoardChanger } from "./use-board";
import { usePendingCall } from "@shared/hooks/use-pending-call";

/**
 * Approval and launch, kept apart: approving a revision launches nothing, and a dispatch starts the
 * approved revision once through the plan's Start. A plan changed since its approval says so here,
 * before anything acts on the old approval; the run a dispatch started is linked, or why it failed.
 */
export const LaunchPanel = ({ projectId, board, change, choices }: Readonly<{ projectId: string; board: BoardDetail; change: BoardChanger; choices: readonly { value: string; label: string }[] }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const format = useFormat();
  const [seat, setSeat] = useState<string | null>(null);
  const approve = usePendingCall("board.approve");
  const dispatch = usePendingCall("board.dispatch");
  const { approved, dispatched, planRevision } = board;
  const planName = usePlans(projectId).data?.plans.find((plan) => plan.key === board.planKey)?.name ?? null;
  const moved = approved !== null && planRevision !== null && approved.revision !== planRevision;
  const send = () => {
    if (seat === null || planRevision === null) return;
    const { host, model, effort } = startSeatOfChoice(seat);
    void dispatch.run(() => change({ op: "dispatch", planRevision, host, ...(model === undefined ? {} : { model }), ...(effort === undefined ? {} : { effort }) }, true));
  };
  return (
    <Stack gap="sm" data-testid="board-launch">
      <Text size="xs" c="dimmed">{t("board.launch.hint")}</Text>
      {planName !== null && (
        <Anchor component={Link} to={schedulePlanPath(projectId, planName)} size="sm" data-testid="board-schedule">
          {t("board.launch.schedule")}
        </Anchor>
      )}
      {approved === null ? (
        <Text size="sm">{t("board.launch.notApproved")}</Text>
      ) : (
        <Text size="sm" data-testid="board-approved">{t("board.launch.approved", { revision: approved.revision, at: format.dateTime(approved.at) })}</Text>
      )}
      {moved && (
        <Alert color="yellow" variant="light" data-testid="board-changed-scope" title={t("board.launch.movedTitle")}>
          {t("board.launch.moved", { approved: approved.revision, now: planRevision })}
        </Alert>
      )}
      <Button size="xs" variant="light" style={{ alignSelf: "flex-start" }} disabled={planRevision === null || (approved !== null && !moved)} loading={approve.pending} onClick={() => { if (planRevision !== null) void approve.run(() => change({ op: "approve", planRevision })); }}>
        {planRevision === null ? t("board.launch.approveNone") : t("board.launch.approve", { revision: planRevision })}
      </Button>
      <BoardProblem error={approve.error} />
      {approved !== null && (
        <Group align="flex-end" gap="xs">
          <Select size="xs" label={t("board.launch.seat")} data={[...choices]} value={seat} onChange={setSeat} searchable comboboxProps={{ withinPortal: false }} style={{ flex: 1, minInlineSize: 200 }} />
          <Button size="xs" disabled={seat === null || planRevision === null} loading={dispatch.pending} onClick={send}>
            {t("board.launch.dispatch")}
          </Button>
        </Group>
      )}
      <BoardProblem error={dispatch.error} />
      {dispatched !== null && (
        <Stack gap={4} data-testid="board-dispatched">
          {dispatched.shift !== null && (
            <Text size="sm">
              {t("board.launch.dispatchedAs", { revision: dispatched.revision, at: format.dateTime(dispatched.at) })}{" "}
              <Anchor component={Link} to={projectShiftPath(projectId, dispatched.shift)} size="sm">
                {dispatched.shift}
              </Anchor>
            </Text>
          )}
          {dispatched.failure !== null && <Text size="sm" c="red">{t("board.launch.failed", { revision: dispatched.revision, failure: dispatched.failure })}</Text>}
        </Stack>
      )}
    </Stack>
  );
};
