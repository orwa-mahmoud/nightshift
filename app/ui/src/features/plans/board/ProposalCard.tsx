import type { BoardDetail, Proposal, ProposalStage, RouteMode } from "@contracts/board";
import { PROPOSAL_STATES, ROUTE_MODES } from "@contracts/board";
import type { CouncilParticipant } from "@contracts/council";
import { REQUESTER } from "@contracts/delegation";
import { NAMESPACES } from "@core/constants";
import { ActionIcon, Badge, Button, Checkbox, Group, Paper, Select, Stack, Text, Textarea } from "@mantine/core";
import { ConfirmDialog } from "@shared/ui/ConfirmButton";
import surfaces from "@shared/ui/surfaces.module.css";
import { IconArrowDown, IconArrowUp } from "@tabler/icons-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { isPresent, nameIn, oneOf, recipientsOf, stillThere } from "../council/requests";
import { RecipientPicker } from "../council/RecipientPicker";
import { titleText } from "../item-title";

import { BoardProblem } from "./BoardProblem";
import { CompareRevisions } from "./CompareRevisions";
import { PositionBadge } from "./PositionBadge";
import { authorIn, latestAnswers, latestRevision, nextStage, STAGES, stagesOf, withEditBlock, writtenAsEdits } from "./requests";
import { partName, type PlanParts } from "./target";
import type { BoardChanger } from "./use-board";
import { WorkflowEditor } from "./WorkflowEditor";
import { InlineText } from "@shared/markdown/InlineText";
import { usePendingCall } from "@shared/hooks/use-pending-call";
import { useHeldWords } from "@shared/ui/held-words";

const STATE_COLOURS = { open: "blue", accepted: "teal", "set-aside": "gray", later: "yellow" } as const;
const PANELS = { revise: "revise", route: "route", compare: "compare", workflow: "workflow" } as const;
type Panel = (typeof PANELS)[keyof typeof PANELS];
const MODES: readonly RouteMode[] = Object.values(ROUTE_MODES);

/** Sends a proposal's latest revision to participants the person picks, for one stage, in one of the three ways. */
const RouteForm = ({ board, proposal, participants, change }: Readonly<{ board: BoardDetail; proposal: Proposal; participants: readonly CouncilParticipant[]; change: BoardChanger }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const [stage, setStage] = useState<ProposalStage | null>(nextStage(stagesOf(board, proposal), proposal.stage));
  const [picked, setPicked] = useState<string[]>([]);
  const [mode, setMode] = useState<RouteMode>(ROUTE_MODES.independent);
  const call = usePendingCall("board.route");
  const to = stillThere(picked, participants);
  if (board.councilId === null) return <Text size="xs" c="dimmed">{t("board.route.alone")}</Text>;
  if (participants.length > 0 && !participants.some(isPresent)) return <Text size="xs" c="dimmed">{t("council.composer.nobody")}</Text>;
  const place = { title: titleText(proposal.title) };
  return (
    <Stack gap="xs" data-testid="board-route">
      <Group grow align="flex-end">
        <Select
          size="xs"
          label={t("board.route.stage")}
          aria-label={t("board.route.stageOf", place)}
          data={STAGES.map((value) => ({ value, label: t(`board.stages.${value}`) }))}
          value={stage}
          onChange={(value) => { setStage(oneOf(STAGES, value)); }}
          placeholder={t("board.workflow.pick")}
          allowDeselect={false}
        />
        <Select
          size="xs"
          label={t("board.route.mode")}
          aria-label={t("board.route.modeOf", place)}
          data={MODES.map((value) => ({ value, label: t(`board.route.modes.${value}`) }))}
          value={mode}
          onChange={(value) => { setMode(oneOf(MODES, value) ?? ROUTE_MODES.independent); }}
          allowDeselect={false}
        />
      </Group>
      <RecipientPicker participants={participants} groups={false} label={t("board.route.to")} placeholder={t("board.route.pick")} description={mode === ROUTE_MODES.ordered ? t("board.route.orderedHint") : undefined} value={to} onChange={setPicked} />
      <Button
        size="xs"
        style={{ alignSelf: "flex-start" }}
        disabled={stage === null || to.length === 0}
        loading={call.pending}
        onClick={() => {
          if (stage === null) return;
          void call.run(() => change({ op: "route", id: proposal.id, stage, to: recipientsOf(to), mode })).then((done) => { if (done) setPicked([]); });
        }}
      >
        {t("board.route.send")}
      </Button>
      <BoardProblem error={call.error} />
    </Stack>
  );
};

/** A new revision of the proposal's text, from its latest one; the earlier ones stay to compare. */
const ReviseForm = ({ proposal, draft, onDraft, change, onDone }: Readonly<{
  proposal: Proposal;
  /** What the person typed and did not save yet; null while the latest revision stands as it is. */
  draft: string | null;
  onDraft: (text: string | null) => void;
  change: BoardChanger;
  onDone: () => void;
}>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const latest = latestRevision(proposal)?.text ?? "";
  const text = draft ?? latest;
  const call = usePendingCall("board.revise");
  const unchanged = text.trim() === "" || text === latest;
  const save = () => {
    void call.run(() => change({ op: "revise", id: proposal.id, text })).then((done) => {
      if (!done) return;
      onDraft(null);
      onDone();
    });
  };
  return (
    <form onSubmit={(event) => { event.preventDefault(); if (!unchanged) save(); }}>
      <Stack gap="xs">
        <Textarea label={t("board.revise.label")} aria-label={t("board.revise.labelOf", { title: titleText(proposal.title) })} value={text} onChange={(event) => { onDraft(event.currentTarget.value); }} readOnly={call.pending} autosize minRows={3} dir="auto" />
        <Group gap="xs">
          <Button type="submit" size="xs" disabled={unchanged} loading={call.pending}>
            {t("board.revise.save")}
          </Button>
          {writtenAsEdits(proposal.scope) && (
            <Button size="xs" variant="subtle" onClick={() => { onDraft(withEditBlock(text)); }}>
              {t("board.add.editBlock")}
            </Button>
          )}
        </Group>
        <BoardProblem error={call.error} />
      </Stack>
    </form>
  );
};

/**
 * One proposal: what it is about, where it stands, its latest text, and every change the person
 * makes to it: move it, revise it, route it, compare its revisions, set its own stages, accept it
 * into the plan, keep it for later or set it aside.
 */
export const ProposalCard = ({ board, proposal, participants, parts, change, earlier, later, selected, onSelect }: Readonly<{
  board: BoardDetail;
  proposal: Proposal;
  participants: readonly CouncilParticipant[];
  /** What the plan has for a proposal to be about; null until it is read. */
  parts: PlanParts | null;
  change: BoardChanger;
  /** The proposals just before and after it on the board, whose places a move takes. */
  earlier: Proposal | null;
  later: Proposal | null;
  /** Whether it is picked to combine with others; undefined when it cannot be. */
  selected?: boolean;
  onSelect?: (selected: boolean) => void;
}>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { t: tCommon } = useTranslation();
  const [panel, setPanel] = useState<Panel | null>(null);
  /** The revision being written, kept while its panel is closed. */
  const [draft, setDraft] = useState<string | null>(null);
  const call = usePendingCall("board.proposal");
  const latest = latestRevision(proposal);
  const isUnsaved = draft !== null && draft !== (latest?.text ?? "");
  useHeldWords(isUnsaved);
  /** The change that takes the proposal off the board, and what is being written with it, while the person is asked about that. */
  const [leaving, setLeaving] = useState<{ readonly action: string; readonly go: () => void } | null>(null);
  const parted = proposal.disagreement;
  const names = (ids: readonly string[]) => ids.map((id) => authorIn(participants, id, t("council.entries.owner"))).join(", ");
  const answers = latestAnswers(proposal);
  const inFlight = proposal.routes.filter((route) => route.waiting.length > 0);
  const combinedInto = proposal.combinedInto === null ? null : (board.proposals.find((other) => other.id === proposal.combinedInto)?.title ?? proposal.combinedInto);
  const title = titleText(proposal.title);
  const place = { title };
  const aboutOf = (target: string): string => {
    const name = parts === null ? target : partName(parts, target);
    return name === null ? t("board.proposal.targetGone", { target }) : t("board.proposal.target", { target: name });
  };
  const onTheBoard = proposal.state === PROPOSAL_STATES.open || proposal.state === PROPOSAL_STATES.later;
  /** One change at a time: each is made from the board the one before it left. */
  const run = (send: () => Promise<unknown>) => { if (!call.pending) void call.run(send); };
  const takeOff = (action: string, send: () => Promise<unknown>) => {
    if (isUnsaved) setLeaving({ action, go: () => { run(send); } });
    else run(send);
  };
  const toggle = (next: Panel) => { setPanel(panel === next ? null : next); };
  return (
    <Paper p="sm" radius="md" className={surfaces.solid} data-testid="board-proposal" data-proposal={proposal.id} data-state={proposal.state} data-flag={parted ? "disagrees" : undefined}>
      <Stack gap="xs">
        <Group justify="space-between" align="flex-start" gap="xs">
          <Group gap="xs" wrap="nowrap" align="flex-start" style={{ flex: "1 1 12rem", minInlineSize: 0 }}>
            {onSelect !== undefined && <Checkbox aria-label={t("board.combine.pick", place)} checked={selected === true} onChange={(event) => { onSelect(event.currentTarget.checked); }} mt={2} />}
            <Stack gap={2} style={{ minInlineSize: 0 }}>
              <Text fw={600} size="sm" dir="auto" style={{ overflowWrap: "anywhere" }}>
                <InlineText text={proposal.title} />
              </Text>
              <Text size="xs" c="dimmed">
                {proposal.by === REQUESTER ? t("board.proposal.byYou") : t("board.proposal.by", { by: nameIn(participants, proposal.by) })}
                {proposal.target !== null && ` · ${aboutOf(proposal.target)}`}
              </Text>
            </Stack>
          </Group>
          <Group gap={4}>
            {parted && <Badge variant="filled" color="red">{t("board.proposal.disagreement")}</Badge>}
            <Badge variant="light" color="grape">{t(`board.scopes.${proposal.scope}`)}</Badge>
            {proposal.stage !== null && <Badge variant="light">{t(`board.stages.${proposal.stage}`)}</Badge>}
            <Badge variant="light" color={STATE_COLOURS[proposal.state]}>{t(`board.states.${proposal.state}`)}</Badge>
            {onTheBoard && (
              <>
                <ActionIcon size="sm" variant="subtle" color="gray" disabled={earlier === null} aria-label={t("board.proposal.earlier", place)} onClick={() => { if (earlier !== null) run(() => change({ op: "move", id: proposal.id, to: earlier.position })); }}>
                  <IconArrowUp size={14} />
                </ActionIcon>
                <ActionIcon size="sm" variant="subtle" color="gray" disabled={later === null} aria-label={t("board.proposal.later", place)} onClick={() => { if (later !== null) run(() => change({ op: "move", id: proposal.id, to: later.position })); }}>
                  <IconArrowDown size={14} />
                </ActionIcon>
              </>
            )}
          </Group>
        </Group>
        {latest !== null && (
          <Text size="sm" dir="auto" style={{ whiteSpace: "pre-wrap", overflowWrap: "anywhere" }} data-testid="board-proposal-text">
            <InlineText text={latest.text} />
          </Text>
        )}
        {inFlight.map((route, index) => (
          <Text key={`${route.at}-${String(index)}`} size="xs" c="blue" data-testid="board-route-waiting">
            {t("board.proposal.waiting", { stage: t(`board.stages.${route.stage}`), revision: route.revision, to: names(route.to), waiting: names(route.waiting) })}
          </Text>
        ))}
        {answers.length > 0 && (
          <Group gap={4} data-testid="board-answers">
            {answers.map((response) => (
              <PositionBadge key={response.participant} response={response} name={nameIn(participants, response.participant)} />
            ))}
          </Group>
        )}
        {proposal.saved !== null && (
          <Text size="xs" c={proposal.saved.holds ? "teal" : "red"} data-testid="board-saved" data-flag={proposal.saved.holds ? "holds" : "missing"}>
            {proposal.saved.holds ? t("board.proposal.savedHolds") : t("board.proposal.savedMissing", { missing: proposal.saved.missing.join("; ") })}
          </Text>
        )}
        {combinedInto !== null && <Text size="xs" c="dimmed">{t("board.proposal.combinedInto", { title: titleText(combinedInto) })}</Text>}
        <Group gap="xs">
          {onTheBoard && (
            <Button size="compact-xs" disabled={board.planRevision === null} loading={call.pending} onClick={() => { const planRevision = board.planRevision; if (planRevision !== null) takeOff(t("board.proposal.accept"), () => change({ op: "accept", id: proposal.id, planRevision })); }}>
              {t("board.proposal.accept")}
            </Button>
          )}
          {proposal.state === PROPOSAL_STATES.open && (
            <Button size="compact-xs" variant="light" onClick={() => { run(() => change({ op: "state", id: proposal.id, state: PROPOSAL_STATES.later })); }}>
              {t("board.proposal.keepForLater")}
            </Button>
          )}
          {(proposal.state === PROPOSAL_STATES.later || proposal.state === PROPOSAL_STATES.setAside) && (
            <Button size="compact-xs" variant="light" onClick={() => { run(() => change({ op: "state", id: proposal.id, state: PROPOSAL_STATES.open })); }}>
              {t("board.proposal.reopen")}
            </Button>
          )}
          {onTheBoard && (
            <Button size="compact-xs" variant="subtle" color="gray" onClick={() => { takeOff(t("board.proposal.setAside"), () => change({ op: "state", id: proposal.id, state: PROPOSAL_STATES.setAside })); }}>
              {t("board.proposal.setAside")}
            </Button>
          )}
        </Group>
        <BoardProblem error={call.error} />
        <Group gap={4}>
          {(onTheBoard ? Object.values(PANELS) : [PANELS.compare]).map((name) => (
            <Button key={name} size="compact-xs" variant={panel === name ? "light" : "subtle"} aria-pressed={panel === name} aria-label={t(`board.panels.${name}Of`, place)} onClick={() => { toggle(name); }}>
              {t(`board.panels.${name}`)}
            </Button>
          ))}
        </Group>
        {/* A new revision answers what refused the one before it. */}
        {panel === PANELS.revise && <ReviseForm proposal={proposal} draft={draft} onDraft={setDraft} change={change} onDone={call.clear} />}
        {panel === PANELS.route && <RouteForm board={board} proposal={proposal} participants={participants} change={change} />}
        {panel === PANELS.compare && <CompareRevisions proposal={proposal} planRevision={board.planRevision} participants={participants} />}
        {panel === PANELS.workflow && (
          <WorkflowEditor
            stages={stagesOf(board, proposal)}
            name={title}
            follows={proposal.workflow === null}
            onChange={(stages) => { run(() => change({ op: "workflow", id: proposal.id, stages })); }}
            onFollow={() => { run(() => change({ op: "workflow", id: proposal.id, stages: null })); }}
          />
        )}
        {leaving !== null && <ConfirmDialog opened title={tCommon("confirm.title", { action: leaving.action })} body={tCommon("unsaved.body")} action={leaving.action} onClose={() => { setLeaving(null); }} onConfirm={leaving.go} />}
      </Stack>
    </Paper>
  );
};
