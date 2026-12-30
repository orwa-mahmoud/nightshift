import type { ShiftDetail } from "@contracts/shifts";
import type { Night, NightEvent } from "../night";
import { HelperLine } from "../HelperLine";
import { NAMESPACES } from "@core/constants";
import { Anchor, Text } from "@mantine/core";
import { decisionKey } from "@shared/decisions/answer";
import { DecisionReader } from "@shared/decisions/DecisionView";
import { useOpenedDecision } from "@shared/decisions/use-opened-decision";
import type { useProjectQuestions } from "@shared/decisions/use-open-decisions";
import { projectShiftPath } from "@shared/project-tabs";
import { Dialog } from "@shared/ui/Dialog";
import { useCallback, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";
import { atWork } from "../at-work";
import { ShiftActions } from "../shift-panels";
import { ITEM_TABS, itemOfDecisions } from "../item-records";
import { useShiftDecisions } from "../shift-decisions";
import { OPEN_KINDS, openedByReceipt, type OpenRecord, ShiftReader } from "../ShiftReader";
import { useWorkerName } from "./FloorGlance";
import type { FloorPick } from "./floor-scene";
import { COORDINATOR, type FloorWorker, HELPER } from "./replay";

const NO_EVENTS: readonly NightEvent[] = [];

/** Opens an agent's own page; says so plainly when the records hold none for it. */
const AgentLink = ({ projectId, agentPageId }: Readonly<{ projectId: string; agentPageId: string | undefined }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  if (agentPageId === undefined) {
    return (
      <Text size="sm" c="dimmed">
        {t("floor.noAgentPage")}
      </Text>
    );
  }
  return (
    <Anchor component={Link} to={projectShiftPath(projectId, agentPageId)}>
      {t("floor.openAgent")}
    </Anchor>
  );
};

/** The agent a figure on the floor stands for: the same role, item and number. */
const agentPageOf = (agents: ShiftDetail["agents"], worker: FloorWorker | undefined) =>
  worker === undefined || worker.role === COORDINATOR || worker.role === HELPER ? undefined : agents.find((agent) => agent.role === worker.role && agent.itemId === worker.itemId && agent.number === worker.number);

/** What the reader shows: what it stepped to from the picked station's own item, else that item. */
const shownRecordOf = (pickedId: string | null, stepped: { readonly from: string; readonly to: OpenRecord } | null): OpenRecord | null => {
  if (pickedId === null) return null;
  return stepped?.from === pickedId ? stepped.to : { kind: OPEN_KINDS.item, id: pickedId, tab: ITEM_TABS.plan };
};

/** The worker picked, as it stood on the floor then: what is open for it stays when the worker leaves. */
const usePickedWorker = (picked: FloorPick | null, workers: readonly FloorWorker[]): FloorWorker | undefined => {
  const [kept, setKept] = useState<{ readonly pick: FloorPick; readonly worker: FloorWorker } | null>(null);
  if (picked?.kind !== "worker") return undefined;
  if (kept?.pick === picked) return kept.worker;
  const worker = workers.find(({ id }) => id === picked.workerId);
  if (worker !== undefined) setKept({ pick: picked, worker });
  return worker;
};

interface FloorPickedProps {
  readonly projectId: string;
  readonly shift: ShiftDetail;
  readonly timeline: Night | undefined;
  readonly workers: readonly FloorWorker[];
  readonly decisions: ReturnType<typeof useProjectQuestions>;
  readonly picked: FloorPick | null;
  readonly onPick: (pick: FloorPick | null) => void;
  readonly numberOf: (itemId: string | null) => number;
}

/** What was picked on the floor, opened over it: a station's item, a decision to answer, or one of the workers. */
export const FloorPicked = ({ projectId, shift, timeline, workers, decisions, picked, onPick, numberOf }: FloorPickedProps) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const workerName = useWorkerName();
  const pickedItem = picked?.kind === "station" ? shift.items.find((item) => item.id === picked.itemId) : undefined;
  const pickedDecision = picked?.kind === "decision" ? (decisions.find((decision) => decision.id === picked.decisionId) ?? null) : null;
  /** What the reader moved to from the picked station's own item. */
  const [stepped, setStepped] = useState<{ readonly from: string; readonly to: OpenRecord } | null>(null);
  const pickedId = pickedItem?.id ?? null;
  const openRecord = useCallback(
    (to: OpenRecord | null) => {
      if (to === null || pickedId === null) {
        setStepped(null);
        onPick(null);
      } else setStepped({ from: pickedId, to });
    },
    [pickedId, onPick],
  );
  const openDecision = useCallback(
    (key: string | null) => {
      const decision = decisions.find((candidate) => decisionKey(candidate) === key);
      onPick(decision === undefined ? null : { kind: "decision", decisionId: decision.id });
    },
    [decisions, onPick],
  );
  // A decision opened from an item's window opens over it; one picked on the floor stands alone.
  const { opened, openCard, openFull, onOpen } = useOpenedDecision(`${projectId}/${shift.id}`);
  const events = timeline?.events ?? NO_EVENTS;
  const ofShift = useShiftDecisions(projectId, shift, events);
  const itemOfDecision = useMemo(() => itemOfDecisions(shift, events, ofShift.decisions), [shift, events, ofShift.decisions]);
  const openReceipt = useCallback((id: string) => { openRecord(openedByReceipt(shift, id)); }, [shift, openRecord]);
  const pickedWorker = usePickedWorker(picked, workers);
  const agentPage = agentPageOf(shift.agents, pickedWorker);
  const pickedTitle = (): string => {
    if (pickedWorker === undefined || pickedWorker.role === COORDINATOR) return workerName({ role: COORDINATOR, number: null });
    return pickedWorker.itemId === null ? workerName(pickedWorker) : t("floor.onItem", { who: workerName(pickedWorker), number: numberOf(pickedWorker.itemId) });
  };
  const ofWorker = (worker: FloorWorker) => {
    if (worker.helper !== undefined) return <HelperLine helper={worker.helper} itemNumber={shift.items.find(({ id }) => id === worker.itemId)?.number} />;
    if (worker.id !== COORDINATOR) return <AgentLink projectId={projectId} agentPageId={agentPage?.id} />;
    return <ShiftActions shift={shift} projectId={projectId} work={atWork(shift, shift.items, timeline)} otherwise={<Text size="sm" c="dimmed">{t("floor.noMessages")}</Text>} />;
  };
  const close = () => { onPick(null); };
  return (
    <>
      <ShiftReader projectId={projectId} shift={shift} timeline={timeline} decisions={ofShift} itemOfDecision={itemOfDecision} onOpenReceipt={openReceipt} onOpenDecision={openCard} onFullDecision={openFull} open={shownRecordOf(pickedId, stepped)} onOpen={openRecord} />
      <DecisionReader decisions={decisions} {...(pickedDecision === null ? { ...opened, onOpen } : { openKey: decisionKey(pickedDecision), onOpen: openDecision })} />
      <Dialog
        opened={pickedWorker !== undefined}
        onClose={close}
        size="lg"
        title={pickedTitle()}
      >
        {pickedWorker !== undefined && ofWorker(pickedWorker)}
      </Dialog>
    </>
  );
};
