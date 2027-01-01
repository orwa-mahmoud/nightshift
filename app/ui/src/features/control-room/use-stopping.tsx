import { CONTROL_STOP_OUTCOMES, type ControlAgent, type ControlProcess } from "@contracts/control-room";
import { AGENT_ROLES } from "@contracts/shifts";
import { NAMESPACES } from "@core/constants";
import { Alert, Text } from "@mantine/core";
import { isRecord } from "@shared/catalog/arguments";
import { useClick } from "@shared/catalog/use-click";
import { REPRESENTATIVE_KEYS } from "@shared/delegation/guidance";
import { plainWords } from "@shared/markdown/parse";
import { ConfirmDialog } from "@shared/ui/ConfirmButton";
import { StateView } from "@shared/ui/StateView";
import { type ReactNode, useState } from "react";
import { useTranslation } from "react-i18next";
import { roleOf, workOf } from "./agent-words";
import { STOP_PROCESS_KEY } from "./ControlRoomActions";

/** What the person pointed at: a whole agent, or one process with how many are below it. */
export type StopTarget = { readonly agent: ControlAgent } | { readonly process: ControlProcess; readonly below: number };

interface Question {
  readonly title: string;
  readonly body: readonly string[];
  readonly action: string;
}

const useQuestion = () => {
  const { t } = useTranslation(NAMESPACES.controlRoom);
  const { t: tShifts } = useTranslation(NAMESPACES.shifts);
  const ofShift = (agent: ControlAgent, title: string): Question =>
    roleOf(agent) === AGENT_ROLES.coordinator
      ? { title: tShifts("actions.stopTitle", { title: plainWords(title) }), body: [t("stop.shiftBody")], action: tShifts("actions.stop") }
      : { title: t("stop.agentTitle", { name: workOf(agent) }), body: [tShifts("actions.stopAgentBody")], action: tShifts("actions.stopAgent") };
  return (target: StopTarget): Question => {
    if ("process" in target) {
      const { process, below } = target;
      return { title: t("stop.processTitle", { name: process.name }), body: [...(below > 0 ? [t("stop.processWith", { count: below })] : []), t("stop.processBody")], action: t("stop.process") };
    }
    const { agent } = target;
    if (agent.shift !== null) return ofShift(agent, agent.shift.title);
    return {
      title: t("stop.agentTitle", { name: workOf(agent) }),
      body: [
        t("stop.noShift"),
        ...(agent.isApplication ? [t("stop.application", { name: agent.hostTitle, count: agent.conversations.length })] : []),
        t("stop.takes", { count: agent.processes.length }),
      ],
      action: t("stop.agent"),
    };
  };
};

/** The outcomes after which nothing was stopped, each with words that say why. */
const REFUSALS = [CONTROL_STOP_OUTCOMES.gone, CONTROL_STOP_OUTCOMES.notAgents, CONTROL_STOP_OUTCOMES.onShift] as const;

const nameOf = (target: StopTarget): string => ("process" in target ? target.process.name : workOf(target.agent));
const processOf = (target: StopTarget): Pick<ControlProcess, "pid" | "startedAt"> => ("process" in target ? target.process : target.agent);

/** Stopping, asked about first, with what came of it. It stands above the cards, since the one it was asked on may be gone by then. */
export const useStopping = (): { readonly ask: (target: StopTarget) => void; readonly busy: number | null; readonly view: ReactNode } => {
  const { t } = useTranslation(NAMESPACES.controlRoom);
  const { t: tHealth } = useTranslation(NAMESPACES.health);
  const question = useQuestion();
  const { click, busy, error, result } = useClick();
  const [target, setTarget] = useState<StopTarget | null>(null);
  const [asking, setAsking] = useState(false);
  /** The question whether to end it by force was answered with a no. */
  const [left, setLeft] = useState(false);
  const stop = (what: StopTarget, force: boolean) => {
    setLeft(false);
    if ("agent" in what && what.agent.shift !== null) {
      const { projectId, ownId } = what.agent.shift;
      void click(REPRESENTATIVE_KEYS.stopShift, { projectId, shiftId: ownId, reason: "" });
      return;
    }
    const { pid, startedAt } = processOf(what);
    void click(STOP_PROCESS_KEY, { pid, startedAt, whole: "agent" in what, force });
  };
  const asked = target === null ? null : question(target);
  const outcome = isRecord(result) ? result.outcome : undefined;
  const refusal = REFUSALS.find((one) => one === outcome);
  const name = target === null ? "" : nameOf(target);
  const wasShift = target !== null && "agent" in target && target.agent.shift !== null;
  const view = (
    <div aria-live="polite">
      {error !== null && <StateView state={{ kind: "failed", message: error }} />}
      {refusal !== undefined && (
        <Alert color="yellow" variant="light" data-testid="not-stopped">
          <Text size="sm">{t(`stop.outcome.${refusal}`, { name })}</Text>
        </Alert>
      )}
      {wasShift && result !== undefined && (
        <Alert variant="light" data-testid="shift-stopping">
          <Text size="sm">{t("stop.shiftAsked")}</Text>
        </Alert>
      )}
      {asked !== null && target !== null && (
        <ConfirmDialog
          opened={asking}
          title={asked.title}
          body={asked.body.map((words) => <Text key={words} size="sm" mb="xs">{words}</Text>)}
          action={asked.action}
          onClose={() => { setAsking(false); }}
          onConfirm={() => { stop(target, false); }}
        />
      )}
      {target !== null && (
        <ConfirmDialog opened={outcome === CONTROL_STOP_OUTCOMES.running && !left} title={tHealth("running.refused", { name })} body={tHealth("running.refusedAbout")} action={tHealth("running.endNow")} onClose={() => { setLeft(true); }} onConfirm={() => { stop(target, true); }} />
      )}
    </div>
  );
  return {
    ask: (what) => {
      setTarget(what);
      setAsking(true);
    },
    busy: busy === null || target === null ? null : processOf(target).pid,
    view,
  };
};
