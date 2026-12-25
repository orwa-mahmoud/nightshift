import { type BoardDetail, type Proposal, type ProposalStage, type RouteMode, ROUTE_MODES } from "@contracts/board";
import type { CouncilParticipant } from "@contracts/council";
import { NAMESPACES } from "@core/constants";
import { Button, Group, Select, Stack, Text } from "@mantine/core";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { isPresent, oneOf, recipientsOf, stillThere } from "../council/requests";
import { RecipientPicker } from "../council/RecipientPicker";
import { BoardProblem } from "./BoardProblem";
import { nextStage, STAGES, stagesOf } from "./requests";
import type { BoardChanger } from "./use-board";
import { usePendingCall } from "@shared/hooks/use-pending-call";
import { plainWords } from "@shared/markdown/parse";

const MODES: readonly RouteMode[] = Object.values(ROUTE_MODES);

/** Sends a proposal's latest revision to participants the person picks, for one stage, in one of the three ways. */
export const RouteForm = ({ board, proposal, participants, change }: Readonly<{ board: BoardDetail; proposal: Proposal; participants: readonly CouncilParticipant[]; change: BoardChanger }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const [stage, setStage] = useState<ProposalStage | null>(nextStage(stagesOf(board, proposal), proposal.stage));
  const [picked, setPicked] = useState<string[]>([]);
  const [mode, setMode] = useState<RouteMode>(ROUTE_MODES.independent);
  const call = usePendingCall("board.route");
  const to = stillThere(picked, participants);
  if (board.councilId === null) return <Text size="xs" c="dimmed">{t("board.route.alone")}</Text>;
  if (participants.length > 0 && !participants.some(isPresent)) return <Text size="xs" c="dimmed">{t("council.composer.nobody")}</Text>;
  const place = { title: plainWords(proposal.title) };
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
