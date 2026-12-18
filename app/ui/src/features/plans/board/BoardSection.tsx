import type { BoardDetail, ProposalScope } from "@contracts/board";
import { PROPOSAL_SCOPES } from "@contracts/board";
import type { CouncilParticipant } from "@contracts/council";
import { MODEL_ROLES } from "@contracts/settings";
import { NAMESPACES } from "@core/constants";
import { Button, Divider, Group, Select, Stack, Text, Textarea, TextInput } from "@mantine/core";
import { useModelChoices } from "@shared/agents/use-agents";
import { QueryState } from "@shared/ui/QueryState";
import { Section } from "@shared/ui/Section";
import { StateView } from "@shared/ui/StateView";
import { IconLayoutKanban } from "@tabler/icons-react";
import { type ReactNode, useState } from "react";
import { useTranslation } from "react-i18next";
import { usePlan } from "../api";
import { useCouncil } from "../council/api";
import { oneOf } from "../council/requests";

import { useBoard } from "./api";
import { BoardProblem } from "./BoardProblem";
import { LaunchPanel } from "./LaunchPanel";
import { ProposalCard } from "./ProposalCard";
import { offBoard, onBoard, withEditBlock, writtenAsEdits } from "./requests";
import { SequencePreview } from "./SequencePreview";
import { type BoardChanger, useBoardActions, useBoardChange } from "./use-board";
import { WorkflowEditor } from "./WorkflowEditor";
import { usePendingCall } from "@shared/hooks/use-pending-call";

const SCOPES: readonly ProposalScope[] = Object.values(PROPOSAL_SCOPES);

/** The council's participants, read when the board routes to one; a board worked alone has none. */
const WithParticipants = ({ councilId, children }: Readonly<{ councilId: string | null; children: (participants: readonly CouncilParticipant[]) => ReactNode }>) =>
  councilId === null ? children([]) : <CouncilParticipants councilId={councilId}>{children}</CouncilParticipants>;

const CouncilParticipants = ({ councilId, children }: Readonly<{ councilId: string; children: (participants: readonly CouncilParticipant[]) => ReactNode }>) => {
  const council = useCouncil(councilId);
  return children(council.data?.participants ?? []);
};

/** A new proposal: one idea, a section of the plan, or the whole plan, kept apart from the plan until it is accepted. */
const AddProposal = ({ change }: Readonly<{ change: BoardChanger }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const [title, setTitle] = useState("");
  const [text, setText] = useState("");
  const [scope, setScope] = useState<ProposalScope>(PROPOSAL_SCOPES.idea);
  const [target, setTarget] = useState("");
  const call = usePendingCall("board.add");
  const ready = title.trim() !== "" && text.trim() !== "" && (scope !== PROPOSAL_SCOPES.section || target.trim() !== "");
  return (
    <Stack gap="xs" data-testid="board-add">
      <Group grow align="flex-end">
        <TextInput label={t("board.add.title")} value={title} onChange={(event) => { setTitle(event.currentTarget.value); }} />
        <Select
          label={t("board.add.scope")}
          data={SCOPES.map((value) => ({ value, label: t(`board.scopes.${value}`) }))}
          value={scope}
          onChange={(value) => { setScope(oneOf(SCOPES, value) ?? PROPOSAL_SCOPES.idea); }}
          allowDeselect={false}
          comboboxProps={{ withinPortal: false }}
        />
        {scope === PROPOSAL_SCOPES.section && <TextInput label={t("board.add.target")} description={t("board.add.targetHint")} value={target} onChange={(event) => { setTarget(event.currentTarget.value); }} />}
      </Group>
      <Textarea label={t("board.add.text")} description={t(`board.add.textHints.${scope}`)} value={text} onChange={(event) => { setText(event.currentTarget.value); }} autosize minRows={3} />
      {writtenAsEdits(scope) && (
        <Button size="xs" variant="subtle" style={{ alignSelf: "flex-start" }} onClick={() => { setText(withEditBlock(text)); }}>
          {t("board.add.editBlock")}
        </Button>
      )}
      <Button
        size="xs"
        style={{ alignSelf: "flex-start" }}
        disabled={!ready}
        loading={call.pending}
        onClick={() => {
          void call
            .run(() => change({ op: "add", title: title.trim(), text, scope, ...(scope === PROPOSAL_SCOPES.section ? { target: target.trim() } : {}) }))
            .then((done) => {
              if (!done) return;
              setTitle("");
              setText("");
              setTarget("");
            });
        }}
      >
        {t("board.add.go")}
      </Button>
      <BoardProblem error={call.error} />
    </Stack>
  );
};

/** Several picked proposals made into one new one; the originals are set aside. */
const CombineForm = ({ ids, change, onDone }: Readonly<{ ids: readonly string[]; change: BoardChanger; onDone: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const [title, setTitle] = useState("");
  const [text, setText] = useState("");
  const call = usePendingCall("board.combine");
  return (
    <Stack gap="xs" data-testid="board-combine">
      <Text size="xs" c="dimmed">{t("board.combine.hint", { count: ids.length })}</Text>
      <TextInput label={t("board.combine.title")} value={title} onChange={(event) => { setTitle(event.currentTarget.value); }} />
      <Textarea label={t("board.combine.text")} value={text} onChange={(event) => { setText(event.currentTarget.value); }} autosize minRows={3} />
      <Button
        size="xs"
        style={{ alignSelf: "flex-start" }}
        disabled={ids.length < 2 || title.trim() === "" || text.trim() === ""}
        loading={call.pending}
        onClick={() => { void call.run(() => change({ op: "combine", ids, title: title.trim(), text })).then((done) => { if (done) onDone(); }); }}
      >
        {t("board.combine.go")}
      </Button>
      <BoardProblem error={call.error} />
    </Stack>
  );
};

/** The board itself: its stages, its proposals in the person's order, those apart from it, the order the plan would run in, and approval and launch. */
const BoardView = ({ projectId, board, participants, change }: Readonly<{ projectId: string; board: BoardDetail; participants: readonly CouncilParticipant[]; change: BoardChanger }>) => {
  const plan = usePlan(projectId, board.planKey);
  const { t } = useTranslation(NAMESPACES.plans);
  const [picked, setPicked] = useState<readonly string[]>([]);
  const workflow = usePendingCall("board.workflow");
  /** A dispatch runs on the agent's default connection, on an agent that works unattended. */
  const choices = useModelChoices({ needs: "worker", role: MODEL_ROLES.coordinator, projectId });
  useBoardActions(board, change, choices.map((choice) => choice.value));
  const shown = onBoard(board);
  const apart = offBoard(board);
  const ids = new Set(board.proposals.map((proposal) => proposal.id));
  const combining = picked.filter((id) => ids.has(id));
  return (
    <Stack gap="md" data-testid="board" data-revision={board.revision}>
      <Text size="xs" c="dimmed">
        {board.councilId === null ? t("board.alone") : t("board.withCouncil")}
        {board.planRevision !== null && ` ${t("council.revision", { revision: board.planRevision })}`}
      </Text>
      <Divider label={t("board.workflow.label")} labelPosition="left" />
      <WorkflowEditor stages={board.workflow} name={t("board.workflow.board")} onChange={(stages) => { void workflow.run(() => change({ op: "workflow", stages })); }} />
      <BoardProblem error={workflow.error} />
      <Divider label={t("board.proposals")} labelPosition="left" />
      {shown.length === 0 ? (
        <StateView state={{ kind: "empty", message: t("board.empty") }} />
      ) : (
        <Stack gap="xs" data-testid="board-proposals">
          {shown.map((proposal, index) => (
            <ProposalCard
              key={proposal.id}
              board={board}
              proposal={proposal}
              participants={participants}
              change={change}
              earlier={shown[index - 1] ?? null}
              later={shown[index + 1] ?? null}
              selected={combining.includes(proposal.id)}
              onSelect={(selected) => { setPicked(selected ? [...combining, proposal.id] : combining.filter((id) => id !== proposal.id)); }}
            />
          ))}
        </Stack>
      )}
      {combining.length > 1 && <CombineForm key={combining.join("|")} ids={combining} change={change} onDone={() => { setPicked([]); }} />}
      <AddProposal change={change} />
      {apart.length > 0 && (
        <>
          <Divider label={t("board.apart")} labelPosition="left" />
          <Stack gap="xs" data-testid="board-apart">
            {apart.map((proposal) => (
              <ProposalCard key={proposal.id} board={board} proposal={proposal} participants={participants} change={change} earlier={null} later={null} />
            ))}
          </Stack>
        </>
      )}
      <Divider label={t("board.sequence.label")} labelPosition="left" />
      <SequencePreview sequence={board.sequence} items={plan.data?.plan.items ?? []} planRevision={board.planRevision} change={change} />
      <Divider label={t("board.launch.label")} labelPosition="left" />
      <LaunchPanel projectId={projectId} board={board} change={change} choices={choices} />
    </Stack>
  );
};

/** The plan's proposal board, an optional view beside the plan and its councils, opened when wanted. */
export const BoardSection = ({ projectId, planKey }: Readonly<{ projectId: string; planKey: string }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const [open, setOpen] = useState(false);
  return (
    <Section title={t("board.label")}>
      <Stack gap="sm">
        <Group justify="space-between">
          <Text size="sm" c="dimmed">{t("board.intro")}</Text>
          <Button size="xs" variant={open ? "subtle" : "light"} leftSection={<IconLayoutKanban size={14} />} aria-expanded={open} onClick={() => { setOpen(!open); }}>
            {open ? t("board.hide") : t("board.show")}
          </Button>
        </Group>
        {open && <OpenBoard projectId={projectId} planKey={planKey} />}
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
