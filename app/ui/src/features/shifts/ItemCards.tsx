import { type CarriedRecord, ITEM_STATES, SHIFT_STATES, type ShiftDetail, type ShiftItem } from "@contracts/shifts";
import type { TimelineResponse } from "@contracts/timeline";
import { classNames } from "@core/class-names";
import { NAMESPACES } from "@core/constants";
import { Group, Paper, Stack, Text, Tooltip } from "@mantine/core";
import { useFormat } from "@shared/format";
import { modelColourOf, modelNameOf } from "@shared/models/models";
import { CardTitle, OpenableCard } from "@shared/table/CardTitle";
import { StateView } from "@shared/ui/StateView";
import surfaces from "@shared/ui/surfaces.module.css";
import { useMemo } from "react";
import { useTranslation } from "react-i18next";
import { AgentsAtWork } from "./AgentsAtWork";
import type { AtWork } from "./at-work";
import { figureAt, useAgentName } from "./floor/agent-name";
import type { Cast } from "./floor/cast";
import { useWorkerName } from "./floor/FloorGlance";
import { crewOf, type ShiftPace } from "./shift-insights";
import { departuresOf, useDepartureWords } from "./floor/departures";
import { ItemStanding, standingColour } from "./ItemStanding";
import { movedItems } from "./moved-work";
import classes from "./shift.module.css";
import { InlineText } from "@shared/markdown/InlineText";

/** One agent on an item, as a small chip in its model's colour. */
const Chip = ({ label, colour }: Readonly<{ label: string; colour: string }>) => (
  <span className={classes.chip}>
    <span className={classes.chipDot} style={{ background: colour }} />
    {label}
  </span>
);

/** The chips of an item: who works on it now; once nobody does, every agent that did; before that, who it is meant for. */
const useChips = (shift: ShiftDetail, cast: Cast) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const { t: tAgents } = useTranslation(NAMESPACES.agents);
  const workerName = useWorkerName();
  const agentName = useAgentName(cast);
  const chip = (key: string, model: string | null, host: string, role?: string) => ({
    key,
    label: [...(role === undefined ? [] : [role]), ...(model === null ? [] : [modelNameOf(model) ?? t("modelNotRecorded")]), tAgents(`hosts.${host}`, { defaultValue: host })].join(" · "),
    colour: modelColourOf(model ?? host),
  });
  const alone = shift.agents.length === 0 && shift.items.every((item) => item.builder === null);
  return (item: ShiftItem, work: AtWork) => {
    const now = work.agents.map((worker) => ({
      key: worker.id,
      label: [workerName(worker), agentName(worker, Number.MAX_SAFE_INTEGER)].filter((part) => part !== null).join(" · "),
      colour: figureAt(cast, worker, Number.MAX_SAFE_INTEGER)?.colour ?? modelColourOf(""),
    }));
    if (now.length > 0) return now;
    const worked = shift.agents.filter((agent) => agent.itemId === item.id).flatMap((agent) => {
      const role = workerName(agent);
      return agent.models.map((model) => chip(`${agent.id}-${model.model}`, model.model, model.host, role));
    });
    if (worked.length > 0) return worked;
    if (item.state === ITEM_STATES.open && item.builder !== null) return [chip("planned", item.builder.model ?? null, item.builder.host)];
    // One left to the Coordinator names it where others work too; alone, it would be on every card.
    if (alone) return [];
    const own = shift.models.find((model) => crewOf(shift)[0]?.hosts.includes(model.host));
    return own === undefined ? [] : [chip("planned", own.model, own.host)];
  };
};

/** One item as a card: its state or the draft it became, who worked it and its own time; a click opens its receipt. */
const ItemCard = ({ projectId, item, draft, work, chips, seconds, since, handovers, onOpen }: Readonly<{ projectId: string; item: ShiftItem; /** The draft it became when its shift was archived. */ draft: CarriedRecord | undefined; /** Who works on it at this moment. */ work: AtWork; chips: ReturnType<ReturnType<typeof useChips>>; seconds: number | undefined; since: string | undefined; /** Who left it and who took it over, a line for each. */ handovers: readonly string[]; onOpen: (receiptId: string) => void }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const format = useFormat();
  const { receiptId } = item;
  const working = item.state === ITEM_STATES.open && since !== undefined;
  const body = (
    <>
      <Group justify="space-between">
        <Text size="xs" c="dimmed">
          {item.number}
        </Text>
        <ItemStanding projectId={projectId} item={item} draft={draft} working={working} />
      </Group>
      {/* The receipt a card opens says the whole title; a card that opens nothing says it itself. */}
      <CardTitle size="sm" fw={500} {...(receiptId === null ? {} : { lineClamp: 2 })}>
        <InlineText text={item.title} />
      </CardTitle>
      <Group gap={6} wrap="wrap">
        {chips.map(({ key, label, colour: chipColour }) => (
          <Chip key={key} label={label} colour={chipColour} />
        ))}
        <Text size="xs" c="dimmed" ms="auto">
          {working ? t("item.since", { time: format.time(since) }) : format.duration(seconds)}
        </Text>
      </Group>
      {/* One agent is named by its chip; several are counted by role as well. */}
      {work.agents.length > 1 && <AgentsAtWork work={work} />}
      {handovers.map((line) => (
        <Text key={line} size="xs" c="dimmed" data-testid="item-handover">
          {line}
        </Text>
      ))}
    </>
  );
  // A button cannot hold the link to the draft, so a moved item's title is the button, as on every card with controls of its own.
  const opensByTitle = draft !== undefined && receiptId !== null;
  const look = { className: classNames(classes.card, opensByTitle ? classes.opensByTitle : undefined, surfaces.solid), style: { "--state-colour": `var(--mantine-color-${standingColour({ item, draft, working })}-6)` }, "data-testid": "shift-item" };
  if (receiptId === null) {
    return (
      <Paper {...look} data-receipt="none">
        {body}
      </Paper>
    );
  }
  if (opensByTitle) {
    return (
      <Paper {...look} data-receipt="some">
        <OpenableCard onOpen={() => { onOpen(receiptId); }}>
          <Stack gap={6}>{body}</Stack>
        </OpenableCard>
      </Paper>
    );
  }
  // An item with a receipt is a button, so the keyboard reaches it and Enter or Space opens the receipt.
  return (
    <Tooltip label={t("actions.openReceipt")}>
      <Paper component="button" type="button" {...look} data-receipt="some" onClick={() => { onOpen(receiptId); }}>
        {body}
      </Paper>
    </Tooltip>
  );
};

/** A shift's items in the order of its list, each as a card. */
export const ItemCards = ({ projectId, shift, work, cast, timeline, pace, onOpen }: Readonly<{ projectId: string; shift: ShiftDetail; work: AtWork; cast: Cast; timeline: TimelineResponse | undefined; pace: ShiftPace; onOpen: (receiptId: string) => void }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const words = useDepartureWords();
  const changes = useMemo(() => (timeline === undefined ? null : departuresOf(shift, timeline)), [shift, timeline]);
  const chipsOf = useChips(shift, cast);
  const drafts = movedItems(shift);
  // No record says which item a subagent it does not name is for.
  const workOn = (item: ShiftItem): AtWork => ({ ...work, agents: work.agents.filter((worker) => worker.itemId === item.id), subagents: 0 });
  if (shift.items.length === 0) return <StateView state={{ kind: "empty", message: t("noItems") }} />;
  return (
    <div className={classes.cards}>
      {shift.items.map((item) => (
        <ItemCard
          key={item.id}
          projectId={projectId}
          item={item}
          draft={drafts.get(item.id)}
          work={workOn(item)}
          chips={chipsOf(item, workOn(item))}
          seconds={pace.itemSeconds.get(item.id)}
          // Nobody works on an item of a shift that does not run, or one whose agent is gone, however far it got.
          since={shift.state === SHIFT_STATES.armed && !work.dropped.has(item.id) ? pace.workingSince.get(item.id) : undefined}
          handovers={changes === null ? [] : changes.departures.filter((departure) => departure.itemId === item.id).map((departure) => words(departure, changes.cast, item.number))}
          onOpen={onOpen}
        />
      ))}
    </div>
  );
};
