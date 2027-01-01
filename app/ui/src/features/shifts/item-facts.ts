import { placeOf, useHostName } from "@shared/agents/use-host-name";
import { AGENT_ROLES, ITEM_STATES, SHIFT_STATES, type ShiftDetail, type ShiftItem } from "@contracts/shifts";
import { NAMESPACES } from "@core/constants";
import { useFormat } from "@shared/format";
import { modelColourOf, modelNameOf } from "@shared/models/models";
import { useCallback } from "react";
import { useTranslation } from "react-i18next";
import type { AtWork } from "./at-work";
import { figureAt, useAgentName } from "./floor/agent-name";
import { type Cast, coordinatorSeats } from "./floor/cast";
import { useWorkerName } from "./floor/FloorGlance";
import { COORDINATOR, HELPER, workerId } from "./floor/replay";
import { useHelperName } from "./HelperLine";
import { tokensOf } from "./receipt-tokens";
import { ownModelOf, type ShiftPace } from "./shift-insights";

/** The role words a receipt names its workers by, as its records write them. */
const RECORDED_ROLES = { Coordinator: AGENT_ROLES.coordinator, Builder: AGENT_ROLES.builder, Reviewer: AGENT_ROLES.reviewer, Judge: AGENT_ROLES.judge } as const;

/** Who a receipt names, each role in the reader's words. */
export const useReceiptAgent = () => {
  const workerName = useWorkerName();
  return useCallback(
    (agent: string) => {
      const said = (word: string) => (word in RECORDED_ROLES ? workerName({ role: RECORDED_ROLES[word as keyof typeof RECORDED_ROLES], number: null }).trim() : word);
      return agent.split(" · ").map((part) => part.split(", ").map(said).join(", ")).join(" · ");
    },
    [workerName],
  );
};

/** What the Coordinator runs on: what it last worked with, else what the shift or its plan says of it. */
export const coordinatorOf = (shift: ShiftDetail, cast: Pick<Cast, "seats">) => coordinatorSeats(cast).at(-1) ?? ownModelOf(shift) ?? shift.planned?.coordinator ?? null;

/** The models the Coordinator worked an item with, each once, as the item's own sessions name them. */
export const coordinatorAt = (cast: Pick<Cast, "seats">, itemId: string) => {
  const seats = coordinatorSeats(cast, itemId);
  const keyOf = (seat: (typeof seats)[number]) => `${placeOf(seat)}/${modelNameOf(seat.model) ?? ""}`;
  return [...new Map(seats.map((seat) => [keyOf(seat), seat])).values()];
};

/**
 * The chips of an item: who works on it now, with the other models it was worked with before; once
 * nobody does, every agent that did; before that, who it is meant for.
 */
export const useChips = (shift: ShiftDetail, cast: Cast) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const hostName = useHostName();
  const workerName = useWorkerName();
  const agentName = useAgentName(cast);
  const helperName = useHelperName();
  const chip = (key: string, model: string | null, ran: Parameters<typeof placeOf>[0], role?: string) => ({
    key,
    label: [...(role === undefined ? [] : [role]), ...(model === null ? [] : [modelNameOf(model) ?? t("modelNotRecorded")]), hostName(placeOf(ran))].join(" · "),
    colour: modelColourOf(model ?? ran.host),
  });
  /** Chips that read the same as one, with their number. */
  const alikeAsOne = <T extends { readonly label: string }>(chips: readonly T[]): readonly T[] =>
    chips.filter(({ label }, at) => chips.findIndex((other) => other.label === label) === at).map((first) => {
      const count = chips.filter((other) => other.label === first.label).length;
      return count === 1 ? first : { ...first, label: t("itemView.times", { count, agent: first.label }) };
    });
  /** The candidates an item's own line plans, those alike as one chip with their number. */
  const candidatesOf = (item: ShiftItem) => {
    const { planned } = shift;
    const competition = planned?.items.find(({ id }) => id === item.id)?.competition ?? null;
    if (competition === null) return [];
    const own = planned?.roles.builder ?? planned?.coordinator ?? coordinatorOf(shift, cast);
    const planning = competition.candidates.flatMap((line) => {
      const seat = line ?? item.builder ?? own;
      return seat?.host === undefined ? [] : [chip("", seat.model ?? null, { ...seat, host: seat.host })];
    });
    return alikeAsOne(planning).map((chipOf) => ({ ...chipOf, key: `candidate-${chipOf.label}` }));
  };
  const alone = shift.agents.length === 0 && shift.items.every((item) => item.builder === null);
  const coordinatorName = workerName({ role: COORDINATOR, number: null });
  /** The Coordinator at an item it worked, a chip for each model; told apart by its role beside others. */
  const ledBy = (item: ShiftItem, isNamed: boolean) =>
    coordinatorAt(cast, item.id).map((seat) => ({ ...chip(`coordinator-${placeOf(seat)}-${seat.model}`, seat.model, seat, isNamed ? coordinatorName : undefined), model: modelNameOf(seat.model) }));
  /** Who an item nobody has worked is meant for. */
  const meantFor = (item: ShiftItem) => {
    if (item.state !== ITEM_STATES.open) return [];
    const candidates = candidatesOf(item);
    if (candidates.length > 0) return candidates;
    if (item.builder !== null) return [chip("planned", item.builder.model ?? null, item.builder)];
    // One left to the Coordinator names it where others work too; alone, it would be on every card.
    const own = alone ? null : coordinatorOf(shift, cast);
    return own?.host === undefined ? [] : [chip("planned", own.model ?? null, { ...own, host: own.host })];
  };
  return (item: ShiftItem, work: AtWork) => {
    const atIt = new Set(work.agents.map(({ id }) => id));
    const now = work.agents.map((worker) => ({
      key: worker.id,
      label: [workerName(worker), agentName(worker, Number.MAX_SAFE_INTEGER)].filter((part) => part !== null).join(" · "),
      colour: figureAt(cast, worker, Number.MAX_SAFE_INTEGER)?.colour ?? modelColourOf(""),
    }));
    const agents = shift.agents.filter((agent) => agent.itemId === item.id);
    const worked = agents.filter(({ role, number }) => role === AGENT_ROLES.coordinator || !atIt.has(workerId(role, number, item.id))).flatMap((agent) => {
      const role = workerName(agent);
      return agent.models.map((model) => ({ ...chip(`${agent.id}-${model.model}`, model.model, model, role), model: modelNameOf(model.model) }));
    });
    const names = new Set([...worked.map(({ model }) => model), ...work.agents.map((worker) => figureAt(cast, worker, Number.MAX_SAFE_INTEGER)?.name ?? null)]);
    /** The Coordinator beside others, where it worked with a model none of them names. */
    const besides = ledBy(item, true).filter(({ model }) => model !== null && !names.has(model));
    if (now.length > 0) return [...now, ...worked.filter(({ model }) => model !== null), ...besides];
    const helped = cast.helpers.filter(({ itemId }) => itemId === item.id).map((helper) => ({
      key: `helper-${helper.id}`,
      label: [workerName({ role: HELPER, number: null }), helperName(helper)].join(" · "),
      colour: modelColourOf(helper.model ?? helper.host),
    }));
    const isHelped = helped.length > 0;
    const led = ledBy(item, isHelped);
    /** Who worked it, when no agent of its own did. A shift with nobody but its Coordinator names it in the receipt's words. */
    const byCoordinator = () => {
      if (led.length === 0) return meantFor(item);
      return alone && !isHelped ? [] : led;
    };
    return [...(worked.length > 0 ? [...worked, ...besides] : byCoordinator()), ...alikeAsOne(helped)];
  };
};

/** The part of a shift's work that is for one item. No record says which item a subagent it does not name is for. */
export const workOn = (work: AtWork, item: ShiftItem): AtWork => ({ ...work, agents: work.agents.filter((worker) => worker.itemId === item.id), subagents: 0 });

/** Since when an item is worked; none where nobody works on it: its shift does not run, or its agent is gone, however far it got. */
export const workedSince = (shift: ShiftDetail, work: AtWork, pace: ShiftPace, itemId: string): string | undefined =>
  shift.state === SHIFT_STATES.armed && !work.dropped.has(itemId) ? pace.workingSince.get(itemId) : undefined;

/** Who works or worked an item, when, for how long and what it used, as its card, its row and its own page show them. */
export interface ItemFacts {
  readonly work: AtWork;
  readonly chips: ReturnType<ReturnType<typeof useChips>>;
  /** Everyone it names: those on its chips, else who its receipt names. */
  readonly who: string;
  readonly working: boolean;
  /** Whether anybody has worked it yet. */
  readonly started: boolean;
  readonly startedAt: string | undefined;
  /** When its work ended; none while it still has work ahead. */
  readonly endedAt: string | undefined;
  /** The time it was worked, as its receipt records it, or the item it is counted with; empty when nothing says. */
  readonly time: string;
  readonly seconds: number | undefined;
  readonly tokens: number | undefined;
}

/** Reads the facts of any item of the shift. */
export const useItemFacts = ({ shift, work, pace, cast }: Readonly<{ shift: ShiftDetail; work: AtWork; pace: ShiftPace; cast: Cast }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const format = useFormat();
  const chipsOf = useChips(shift, cast);
  const receiptAgent = useReceiptAgent();
  const receipts = new Map(shift.receipts.map((receipt) => [receipt.itemId, receipt]));
  return (item: ShiftItem): ItemFacts => {
    const receipt = receipts.get(item.id);
    const own = workOn(work, item);
    const chips = chipsOf(item, own);
    const since = workedSince(shift, work, pace, item.id);
    const working = item.state === ITEM_STATES.open && since !== undefined;
    const ahead = item.state === ITEM_STATES.open && item.closing === null;
    const seconds = receipt?.workingSeconds;
    const spent = seconds === undefined ? "" : format.duration(seconds);
    const timeOf = (): string => {
      if (receipt?.countedWith !== undefined) return seconds === undefined ? t("countedWith", { item: receipt.countedWith }) : t("restCountedWith", { time: spent, item: receipt.countedWith });
      return ahead && seconds !== undefined ? t("receiptCard.soFar", { time: spent }) : spent;
    };
    return {
      work: own,
      chips,
      who: chips.length === 0 ? receiptAgent(receipt?.agent ?? "") : chips.map((chip) => chip.label).join(", "),
      working,
      started: receipt !== undefined || pace.begun.has(item.id),
      startedAt: receipt?.startedAt ?? since,
      endedAt: ahead ? undefined : receipt?.endedAt,
      time: timeOf(),
      seconds,
      tokens: tokensOf(receipt?.tokens),
    };
  };
};
