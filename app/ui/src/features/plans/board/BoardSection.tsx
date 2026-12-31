import type { BoardDetail } from "@contracts/board";
import type { CouncilParticipant } from "@contracts/council";
import { MODEL_ROLES } from "@contracts/settings";
import { NAMESPACES } from "@core/constants";
import { Button, Divider, Group, Stack, Text } from "@mantine/core";
import { useModelChoices } from "@shared/agents/use-agents";
import { QueryState } from "@shared/ui/QueryState";
import { Section } from "@shared/ui/Section";
import { StateView } from "@shared/ui/StateView";
import { IconLayoutKanban } from "@tabler/icons-react";
import { type ReactNode, useState } from "react";
import { useTranslation } from "react-i18next";
import { usePlan } from "../api";
import { useCouncil } from "../council/api";
import { useBoard } from "./api";
import { BoardProblem } from "./BoardProblem";
import { LaunchPanel } from "./LaunchPanel";
import { ProposalCard } from "./ProposalCard";
import { offBoard, onBoard } from "./requests";
import { SequencePreview } from "./SequencePreview";
import { partsOf } from "./target";
import { type BoardChanger, useBoardChange } from "./use-board";
import { WorkflowEditor } from "./WorkflowEditor";
import { usePendingCall } from "@shared/hooks/use-pending-call";
import { AddProposal } from "./AddProposal";
import { CombineForm } from "./CombineForm";
import { useBoardActions } from "./use-board-actions";

/** The council's participants, read when the board routes to one; a board worked alone has none. */
const WithParticipants = ({ councilId, children }: Readonly<{ councilId: string | null; children: (participants: readonly CouncilParticipant[]) => ReactNode }>) =>
  councilId === null ? children([]) : <CouncilParticipants councilId={councilId}>{children}</CouncilParticipants>;

const CouncilParticipants = ({ councilId, children }: Readonly<{ councilId: string; children: (participants: readonly CouncilParticipant[]) => ReactNode }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const council = useCouncil(councilId);
  return (
    <>
      {council.error !== null && <StateView state={{ kind: "failed", message: t("board.councilUnread"), onRetry: () => void council.refetch() }} />}
      {children(council.data?.participants ?? [])}
    </>
  );
};

/** The board itself: its stages, its proposals in the person's order, those apart from it and the order the plan would run in, with approval and launch first, where no proposal hides them. */
const BoardView = ({ projectId, board, participants, change }: Readonly<{ projectId: string; board: BoardDetail; participants: readonly CouncilParticipant[]; change: BoardChanger }>) => {
  const plan = usePlan(projectId, board.planKey);
  const { t } = useTranslation(NAMESPACES.plans);
  const [picked, setPicked] = useState<readonly string[]>([]);
  const workflow = usePendingCall("board.workflow");
  /** A dispatch runs on an agent that works unattended, on any of its connections. */
  const choices = useModelChoices({ connections: true, needs: "shift", role: MODEL_ROLES.coordinator, projectId });
  const parts = plan.data === undefined ? null : partsOf(plan.data.plan);
  useBoardActions(board, change, choices.map((choice) => choice.value), parts);
  const shown = onBoard(board);
  const apart = offBoard(board);
  /** The proposals picked to combine that are still on the board, in the order they were picked. */
  const combining = picked.flatMap((id) => shown.find((proposal) => proposal.id === id) ?? []);
  const canCombine = shown.length > 1;
  const lastPicked = shown.findLast((proposal) => combining.includes(proposal));
  return (
    <Stack gap="md" data-testid="board" data-revision={board.revision}>
      <Text size="xs" c="dimmed">
        {board.councilId === null ? t("board.alone") : t("board.withCouncil")}
      </Text>
      <Divider label={t("board.launch.label")} labelPosition="left" />
      <LaunchPanel projectId={projectId} board={board} change={change} choices={choices} />
      <Divider label={t("board.workflow.label")} labelPosition="left" />
      <WorkflowEditor stages={board.workflow} name={t("board.workflow.board")} onChange={(stages) => { if (!workflow.pending) void workflow.run(() => change({ op: "workflow", stages })); }} />
      <BoardProblem error={workflow.error} />
      <Divider label={t("board.proposals")} labelPosition="left" />
      <AddProposal parts={parts} change={change} />
      {board.proposals.length === 0 && <StateView state={{ kind: "empty", message: t("board.empty") }} />}
      {shown.length > 0 && (
        <Stack gap="xs" data-testid="board-proposals">
          {shown.flatMap((proposal, index) => [
            <ProposalCard
              key={proposal.id}
              board={board}
              proposal={proposal}
              participants={participants}
              parts={parts}
              change={change}
              earlier={shown[index - 1] ?? null}
              later={shown[index + 1] ?? null}
              {...(canCombine ? { selected: combining.includes(proposal), onSelect: (selected: boolean) => { setPicked(selected ? [...picked, proposal.id] : picked.filter((id) => id !== proposal.id)); } } : {})}
            />,
            // Under the last one ticked, so the form is beside what it combines; its key keeps what is typed as it moves.
            ...(canCombine && proposal === lastPicked ? [<CombineForm key="combine" picked={combining} change={change} onDone={() => { setPicked([]); }} />] : []),
          ])}
        </Stack>
      )}
      {apart.length > 0 && (
        <>
          <Divider label={t("board.apart")} labelPosition="left" />
          <Stack gap="xs" data-testid="board-apart">
            {apart.map((proposal) => (
              <ProposalCard key={proposal.id} board={board} proposal={proposal} participants={participants} parts={parts} change={change} earlier={null} later={null} />
            ))}
          </Stack>
        </>
      )}
      <Divider label={t("board.sequence.label")} labelPosition="left" />
      <SequencePreview sequence={board.sequence} items={plan.data?.plan.items ?? []} planRevision={board.planRevision} change={change} />
    </Stack>
  );
};

/** The plan's proposal board, an optional view beside the plan and its councils, opened when wanted. */
export const BoardSection = ({ projectId, planKey }: Readonly<{ projectId: string; planKey: string }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const [open, setOpen] = useState(false);
  /** Once opened it is only hidden again, so what was typed in it stays. */
  const [wasOpened, setWasOpened] = useState(false);
  return (
    <Section title={t("board.label")}>
      <Stack gap="sm">
        <Group justify="space-between">
          <Text size="sm" c="dimmed">{t("board.intro")}</Text>
          <Button size="xs" variant={open ? "subtle" : "light"} leftSection={<IconLayoutKanban size={14} />} aria-expanded={open} onClick={() => { setOpen(!open); setWasOpened(true); }}>
            {open ? t("board.hide") : t("board.show")}
          </Button>
        </Group>
        {wasOpened && (
          <div hidden={!open}>
            <OpenBoard projectId={projectId} planKey={planKey} />
          </div>
        )}
      </Stack>
    </Section>
  );
};

const OpenBoard = ({ projectId, planKey }: Readonly<{ projectId: string; planKey: string }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const board = useBoard(projectId, planKey);
  const change = useBoardChange(projectId, planKey);
  return (
    <QueryState isPending={board.isPending} error={board.error} hasData={board.data !== undefined} onRetry={() => void board.refetch()} failureMessage={t("board.readFailed")}>
      {board.data !== undefined && (
        <WithParticipants councilId={board.data.councilId}>
          {(participants) => <BoardView projectId={projectId} board={board.data} participants={participants} change={change} />}
        </WithParticipants>
      )}
    </QueryState>
  );
};
