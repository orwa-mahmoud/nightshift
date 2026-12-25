import type { ShiftDetail } from "@contracts/shifts";
import type { TimelineResponse } from "@contracts/timeline";
import { NAMESPACES } from "@core/constants";
import { Anchor, Text } from "@mantine/core";
import { decisionKey } from "@shared/decisions/answer";
import { DecisionReader } from "@shared/decisions/DecisionView";
import type { useProjectQuestions } from "@shared/decisions/use-open-decisions";
import { InlineText } from "@shared/markdown/InlineText";
import { projectShiftPath } from "@shared/project-tabs";
import { Dialog } from "@shared/ui/Dialog";
import { useCallback, useState } from "react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";
import { atWork } from "../at-work";
import { ShiftActions } from "../shift-panels";
import { ReceiptReader } from "../shift-records";
import { useWorkerName } from "./FloorGlance";
import type { FloorPick } from "./floor-scene";
import { COORDINATOR, type FloorWorker } from "./replay";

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
  worker === undefined || worker.role === COORDINATOR ? undefined : agents.find((agent) => agent.role === worker.role && agent.itemId === worker.itemId && agent.number === worker.number);

/** The receipt the reader shows: the one it stepped to from the picked station's own, else that station's. */
const shownReceiptOf = (pickedReceipt: string | null, stepped: { readonly from: string; readonly to: string } | null): string | null => {
  if (pickedReceipt === null) return null;
  return stepped?.from === pickedReceipt ? stepped.to : pickedReceipt;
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

/** The item picked on the floor that has no receipt to open yet. */
const NoReceiptDialog = ({ item, onClose }: Readonly<{ item: ShiftDetail["items"][number] | undefined; onClose: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  return (
    <Dialog opened={item?.receiptId === null} onClose={onClose} title={item === undefined ? "" : t("floor.item", { number: item.number })}>
      <Text size="sm">{item !== undefined && <InlineText text={item.title} />}</Text>
      <Text size="sm" c="dimmed" mt="xs">
        {t("floor.noReceipt")}
      </Text>
    </Dialog>
  );
};

interface FloorPickedProps {
  readonly projectId: string;
  readonly shift: ShiftDetail;
  readonly timeline: TimelineResponse | undefined;
  readonly workers: readonly FloorWorker[];
  readonly decisions: ReturnType<typeof useProjectQuestions>;
  readonly picked: FloorPick | null;
  readonly onPick: (pick: FloorPick | null) => void;
  readonly numberOf: (itemId: string | null) => number;
}

/** What was picked on the floor, opened over it: a station's receipt, a decision to answer, or one of the workers. */
export const FloorPicked = ({ projectId, shift, timeline, workers, decisions, picked, onPick, numberOf }: FloorPickedProps) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const workerName = useWorkerName();
  const pickedItem = picked?.kind === "station" ? shift.items.find((item) => item.id === picked.itemId) : undefined;
  const pickedDecision = picked?.kind === "decision" ? (decisions.find((decision) => decision.id === picked.decisionId) ?? null) : null;
  /** The receipt the reader moved to from the picked station's own. */
  const [stepped, setStepped] = useState<{ readonly from: string; readonly to: string } | null>(null);
  const pickedReceipt = pickedItem?.receiptId ?? null;
  const shownReceipt = shownReceiptOf(pickedReceipt, stepped);
  const openReceipt = useCallback(
    (receiptId: string | null) => {
      if (receiptId === null || pickedReceipt === null) {
        setStepped(null);
        onPick(null);
      } else setStepped({ from: pickedReceipt, to: receiptId });
    },
    [pickedReceipt, onPick],
  );
  const openDecision = useCallback(
    (key: string | null) => {
      const decision = decisions.find((candidate) => decisionKey(candidate) === key);
      onPick(decision === undefined ? null : { kind: "decision", decisionId: decision.id });
    },
    [decisions, onPick],
  );
  const pickedWorker = usePickedWorker(picked, workers);
  const agentPage = agentPageOf(shift.agents, pickedWorker);
  const close = () => { onPick(null); };
  return (
    <>
      <ReceiptReader projectId={projectId} shift={shift} receiptId={shownReceipt} onOpen={openReceipt} />
      <NoReceiptDialog item={pickedItem} onClose={close} />
      <DecisionReader decisions={decisions} openKey={pickedDecision === null ? null : decisionKey(pickedDecision)} onOpen={openDecision} />
      <Dialog
        opened={pickedWorker !== undefined}
        onClose={close}
        size="lg"
        title={pickedWorker === undefined || pickedWorker.role === COORDINATOR ? workerName({ role: COORDINATOR, number: null }) : t("floor.onItem", { who: workerName(pickedWorker), number: numberOf(pickedWorker.itemId) })}
      >
        {pickedWorker?.id === COORDINATOR ? <ShiftActions shift={shift} projectId={projectId} work={atWork(shift, shift.items, timeline)} otherwise={<Text size="sm" c="dimmed">{t("floor.noMessages")}</Text>} /> : <AgentLink projectId={projectId} agentPageId={agentPage?.id} />}
      </Dialog>
    </>
  );
};
