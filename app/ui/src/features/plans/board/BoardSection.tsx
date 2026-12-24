import type { BoardDetail, Proposal, ProposalScope } from "@contracts/board";
import { PROPOSAL_SCOPES } from "@contracts/board";
import type { CouncilParticipant } from "@contracts/council";
import { MODEL_ROLES } from "@contracts/settings";
import { NAMESPACES } from "@core/constants";
import { Button, Divider, Group, Select, SimpleGrid, Stack, Text, Textarea, TextInput } from "@mantine/core";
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
import { partName, partsOf, type PlanParts } from "./target";
import { type BoardChanger, useBoardActions, useBoardChange } from "./use-board";
import { WorkflowEditor } from "./WorkflowEditor";
import { usePendingCall } from "@shared/hooks/use-pending-call";
import { useHeldWords } from "@shared/ui/held-words";

const SCOPES: readonly ProposalScope[] = Object.values(PROPOSAL_SCOPES);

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

/** A new proposal: one idea, a section of the plan, or the whole plan, kept apart from the plan until it is accepted. */
const AddProposal = ({ parts, change }: Readonly<{ /** What the plan has to be about; null until it is read. */ parts: PlanParts | null; change: BoardChanger }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const [title, setTitle] = useState("");
  const [text, setText] = useState("");
  useHeldWords(title.trim() !== "" || text.trim() !== "");
  const [scope, setScope] = useState<ProposalScope>(PROPOSAL_SCOPES.idea);
  const [picked, setPicked] = useState<string | null>(null);
  const call = usePendingCall("board.add");
  /** The part picked, while the plan still has it. */
  const target = picked !== null && parts !== null && partName(parts, picked) !== null ? picked : null;
  const isAboutPart = scope === PROPOSAL_SCOPES.section;
  const ready = title.trim() !== "" && text.trim() !== "" && (!isAboutPart || target !== null);
  const add = () => {
    void call
      .run(() => change({ op: "add", title: title.trim(), text, scope, ...(isAboutPart && target !== null ? { target } : {}) }))
      .then((done) => {
        if (!done) return;
        setTitle("");
        setText("");
        setPicked(null);
      });
  };
  return (
    <form onSubmit={(event) => { event.preventDefault(); if (ready) add(); }}>
      <Stack gap="xs" data-testid="board-add">
        <SimpleGrid cols={{ base: 1, sm: isAboutPart ? 3 : 2 }} spacing="xs" style={{ alignItems: "end" }}>
          <TextInput label={t("board.add.title")} value={title} onChange={(event) => { setTitle(event.currentTarget.value); }} readOnly={call.pending} required dir="auto" />
          <Select
            label={t("board.add.scope")}
            data={SCOPES.map((value) => ({ value, label: t(`board.scopes.${value}`) }))}
            value={scope}
            onChange={(value) => { setScope(oneOf(SCOPES, value) ?? PROPOSAL_SCOPES.idea); }}
            allowDeselect={false}
          />
          {isAboutPart && (
            <Select
              label={t("board.add.target")}
              placeholder={t("board.add.targetPick")}
              description={t("board.add.targetHint")}
              data={[{ group: t("contract"), items: parts?.headings ?? [] }, { group: t("items"), items: parts?.items ?? [] }].filter(({ items }) => items.length > 0)}
              nothingFoundMessage={t("board.add.noTarget")}
              value={target}
              onChange={setPicked}
              searchable
              allowDeselect={false}
              required
              dir="auto"
            />
          )}
        </SimpleGrid>
        <Textarea label={t("board.add.text")} description={t(`board.add.textHints.${scope}`)} value={text} onChange={(event) => { setText(event.currentTarget.value); }} readOnly={call.pending} autosize minRows={3} required dir="auto" />
        {writtenAsEdits(scope) && (
          <Button size="xs" variant="subtle" style={{ alignSelf: "flex-start" }} onClick={() => { setText(withEditBlock(text)); }}>
            {t("board.add.editBlock")}
          </Button>
        )}
        <Button type="submit" size="xs" style={{ alignSelf: "flex-start" }} disabled={!ready} loading={call.pending}>
          {t("board.add.go")}
        </Button>
        <BoardProblem error={call.error} />
      </Stack>
    </form>
  );
};

/** Several picked proposals of one kind made into one new one; the originals are set aside. What is typed stays while the picks change. */
const CombineForm = ({ picked, change, onDone }: Readonly<{ picked: readonly Proposal[]; change: BoardChanger; onDone: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const [title, setTitle] = useState("");
  const [text, setText] = useState("");
  useHeldWords(title.trim() !== "" || text.trim() !== "");
  const call = usePendingCall("board.combine");
  const isMixed = new Set(picked.map((proposal) => proposal.scope)).size > 1;
  const ready = !isMixed && title.trim() !== "" && text.trim() !== "";
  if (picked.length < 2) return <Text size="xs" c="dimmed" role="status">{t("board.combine.another")}</Text>;
  const combine = () => { void call.run(() => change({ op: "combine", ids: picked.map((proposal) => proposal.id), title: title.trim(), text })).then((done) => { if (done) onDone(); }); };
  return (
    <form onSubmit={(event) => { event.preventDefault(); if (ready) combine(); }}>
      <Stack gap="xs" data-testid="board-combine">
        <Text size="xs" c="dimmed">{t("board.combine.hint", { count: picked.length })}</Text>
        {isMixed && <Text size="xs" c="orange" role="status">{t("board.combine.mixed")}</Text>}
        <TextInput label={t("board.combine.title")} value={title} onChange={(event) => { setTitle(event.currentTarget.value); }} readOnly={call.pending} required dir="auto" />
        <Textarea label={t("board.combine.text")} value={text} onChange={(event) => { setText(event.currentTarget.value); }} readOnly={call.pending} autosize minRows={3} required dir="auto" />
        <Button type="submit" size="xs" style={{ alignSelf: "flex-start" }} disabled={!ready} loading={call.pending}>
          {t("board.combine.go")}
        </Button>
        <BoardProblem error={call.error} />
      </Stack>
    </form>
  );
};

/** The board itself: its stages, its proposals in the person's order, those apart from it, the order the plan would run in, and approval and launch. */
const BoardView = ({ projectId, board, participants, change }: Readonly<{ projectId: string; board: BoardDetail; participants: readonly CouncilParticipant[]; change: BoardChanger }>) => {
  const plan = usePlan(projectId, board.planKey);
  const { t } = useTranslation(NAMESPACES.plans);
  const [picked, setPicked] = useState<readonly string[]>([]);
  const workflow = usePendingCall("board.workflow");
  /** A dispatch runs on the agent's default connection, on an agent that works unattended. */
  const choices = useModelChoices({ needs: "shift", role: MODEL_ROLES.coordinator, projectId });
  const parts = plan.data === undefined ? null : partsOf(plan.data.plan);
  useBoardActions(board, change, choices.map((choice) => choice.value), parts);
  const shown = onBoard(board);
  const apart = offBoard(board);
  /** The proposals picked to combine that are still on the board, in the order they were picked. */
  const combining = picked.flatMap((id) => shown.find((proposal) => proposal.id === id) ?? []);
  const canCombine = shown.length > 1;
  return (
    <Stack gap="md" data-testid="board" data-revision={board.revision}>
      <Text size="xs" c="dimmed">
        {board.councilId === null ? t("board.alone") : t("board.withCouncil")}
      </Text>
      <Divider label={t("board.workflow.label")} labelPosition="left" />
      <WorkflowEditor stages={board.workflow} name={t("board.workflow.board")} onChange={(stages) => { if (!workflow.pending) void workflow.run(() => change({ op: "workflow", stages })); }} />
      <BoardProblem error={workflow.error} />
      <Divider label={t("board.proposals")} labelPosition="left" />
      {board.proposals.length === 0 && <StateView state={{ kind: "empty", message: t("board.empty") }} />}
      {shown.length > 0 && (
        <Stack gap="xs" data-testid="board-proposals">
          {shown.map((proposal, index) => (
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
            />
          ))}
        </Stack>
      )}
      {canCombine && combining.length > 0 && <CombineForm picked={combining} change={change} onDone={() => { setPicked([]); }} />}
      <AddProposal parts={parts} change={change} />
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
      <Divider label={t("board.launch.label")} labelPosition="left" />
      <LaunchPanel projectId={projectId} board={board} change={change} choices={choices} />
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
