import { scaledText, TYPE_SCALE } from "@core/theme";
import type { ItemState, ShiftDetail, ShiftItem } from "@contracts/shifts";
import { ITEM_STATES } from "@contracts/shifts";
import type { TimelineEvent, TimelineResponse } from "@contracts/timeline";
import { Inlines } from "@shared/markdown/Blocks";
import { parseInline, plainText } from "@shared/markdown/parse";
import { classNames } from "@core/class-names";
import { NAMESPACES } from "@core/constants";
import { Badge, Box, Group, Paper, RingProgress, Stack, Text, Tooltip, UnstyledButton } from "@mantine/core";
import type { OpensDecision } from "@shared/decisions/DecisionCard";
import { useFormat } from "@shared/format";
import { modelColourOf, modelNameOf } from "@shared/models/models";
import { Section } from "@shared/ui/Section";
import { StateView } from "@shared/ui/StateView";
import surfaces from "@shared/ui/surfaces.module.css";
import { IconBolt, IconCalendarTime, IconGavel, IconUsers } from "@tabler/icons-react";
import { useMemo } from "react";
import { useTranslation } from "react-i18next";
import { crewOf, neverWorked, type ShiftPace, workersOf } from "./shift-insights";
import { departuresOf, useDepartureWords } from "./floor/departures";
import { byDay, MOMENT_MARKS } from "./moments";
import type { ShiftDecisions } from "./shift-decisions";
import moments from "./moments.module.css";
import classes from "./shift.module.css";
import { InlineText } from "@shared/markdown/InlineText";

/** The colour each state of an item is written in. */
export const ITEM_COLOURS: Readonly<Record<ItemState, string>> = {
  [ITEM_STATES.open]: "var(--mantine-color-gray-5)",
  [ITEM_STATES.ticked]: "var(--mantine-color-teal-6)",
  [ITEM_STATES.stopped]: "var(--mantine-color-orange-6)",
};

/** An open item that has started and is not done yet. */
const WORKING_COLOUR = "var(--mantine-color-blue-6)";

const PERCENT = 100;

/** Who worked the shift, its time window and its decisions, in one line under its name. */
export const ShiftMeta = ({ shift, pace }: Readonly<{ shift: ShiftDetail; pace: ShiftPace }>) => {
  const { t } = useTranslation(NAMESPACES.runs);
  const { t: tAgents } = useTranslation(NAMESPACES.agents);
  const format = useFormat();
  const crew = crewOf(shift);
  const host = (name: string) => tAgents(`hosts.${name}`, { defaultValue: name });
  const coordinatorHosts = crew[0]?.hosts.map(host).join(", ") ?? "";
  const agentHosts = [...new Set(crew.slice(1).flatMap((group) => group.hosts))].map(host).join(", ");
  const decisions = pace.decisionsParked;
  return (
    <Group gap="lg" c="dimmed">
      {pace.startAt !== null && pace.endAt !== null && !neverWorked(shift) && (
        <Group gap={6}>
          <IconCalendarTime size={14} />
          <Text size="sm">
            {format.range(pace.startAt, pace.endAt)}
          </Text>
        </Group>
      )}
      {coordinatorHosts !== "" && (
        <Group gap={6}>
          <IconUsers size={14} />
          <Text size="sm">
            {t("meta.crew", { coordinator: coordinatorHosts })}
            {agentHosts !== "" && ` · ${t("meta.agents", { hosts: agentHosts })}`}
          </Text>
        </Group>
      )}
      {decisions > 0 && (
        <Group gap={6}>
          <IconGavel size={14} />
          <Text size="sm">{t("meta.decisions", { answered: Math.min(pace.decisionsAnswered, decisions), count: decisions })}</Text>
        </Group>
      )}
    </Group>
  );
};

/** The shift at a glance: its items done, the time it took against one after another, and who worked it. */
export const ShiftHero = ({ shift, pace }: Readonly<{ shift: ShiftDetail; pace: ShiftPace }>) => {
  const { t } = useTranslation(NAMESPACES.runs);
  const { t: tAgents } = useTranslation(NAMESPACES.agents);
  const format = useFormat();
  const total = shift.items.length;
  const done = shift.ticked;
  const crew = workersOf(shift);
  const longest = Math.max(1, ...crew.map((group) => group.seconds));
  const took = neverWorked(shift) ? null : pace.tookSeconds;
  const sequential = pace.oneAfterAnotherSeconds;
  const saving = took !== null && sequential !== null && sequential > took ? 1 - took / sequential : null;
  return (
    <div className={classes.hero}>
      <Section title={t("hero.items")}>
        <Group gap="lg" wrap="nowrap">
          <RingProgress
            size={92}
            thickness={10}
            roundCaps
            sections={total === 0 ? [] : [{ value: (done / total) * PERCENT, color: "teal" }]}
            label={
              <Text ta="center" fw={700} fz="xl">
                {done}
              </Text>
            }
          />
          <Stack gap={2}>
            <Text fz={scaledText(TYPE_SCALE.figure)} fw={600}>
              {shift.open === 0 && shift.stopped === 0 ? t("hero.allDone") : t("hero.toGo", { count: shift.open })}
            </Text>
            <Text size="sm" c="dimmed">
              {t("hero.ticked", { ticked: done, total })}
            </Text>
            <Text size="sm" c="dimmed">
              {t("hero.rest", { stopped: shift.stopped, open: shift.open })}
            </Text>
          </Stack>
        </Group>
      </Section>
      <Section title={t("hero.time")}>
        <Text fz={scaledText(TYPE_SCALE.figure)} fw={600}>
          {took === null && neverWorked(shift) ? t("hero.notStarted") : format.duration(took)}
        </Text>
        {took !== null && (
          <Text size="sm" c="dimmed">
            {t("hero.startToFinish")}
          </Text>
        )}
        {pace.peak > 1 && (
          <Text size="sm" c="dimmed">
            {t("hero.atOnce", { count: pace.peak })}
          </Text>
        )}
        {saving !== null && took !== null && sequential !== null && (
          <div className={classes.compare}>
            <Text size="xs">{t("hero.sideBySide")}</Text>
            <div className={classes.track}>
              <div className={classes.fill} style={{ width: `${String(Math.min(PERCENT, (took / Math.max(took, sequential)) * PERCENT))}%`, background: "var(--mantine-primary-color-filled)" }} />
            </div>
            <Text size="xs">{format.duration(took)}</Text>
            <Text size="xs">{t("hero.oneAfterAnother")}</Text>
            <div className={classes.track}>
              <div className={classes.fill} style={{ width: `${String((sequential / Math.max(took, sequential)) * PERCENT)}%`, background: "var(--mantine-primary-color-2)" }} />
            </div>
            <Text size="xs">{format.duration(sequential)}</Text>
          </div>
        )}
        {saving !== null && (
          <Badge color="teal" variant="light" leftSection={<IconBolt size={12} />} style={{ alignSelf: "flex-start" }}>
            {t("hero.saved", { percent: format.percent(saving) })}
          </Badge>
        )}
      </Section>
      <Section title={t("hero.agents")}>
        <Stack gap="sm">
          {crew.length === 0 && (
            <Text size="sm" c="dimmed">
              {t("hero.noAgent")}
            </Text>
          )}
          {crew.map((group) => (
            <div key={group.key} className={classes.agent} data-testid="crew-group">
              <Group gap={8} wrap="nowrap">
                <span className={classes.swatch} style={{ background: group.colour }} />
                <Text fw={600} truncate>
                  {group.name ?? t("modelNotRecorded")}
                </Text>
                <Text size="xs" c="dimmed" truncate>
                  {group.hosts.map((host) => tAgents(`hosts.${host}`, { defaultValue: host })).join(", ")}
                  {group.agents > 0 ? ` ×${format.number(group.agents)}` : ` · ${t("hero.coordinator")}`}
                </Text>
              </Group>
              <div className={classes.track}>
                <div className={classes.fill} style={{ width: `${String((group.seconds / longest) * PERCENT)}%`, background: group.colour }} />
              </div>
              <Text size="sm" style={{ fontVariantNumeric: "tabular-nums", whiteSpace: "nowrap" }}>
                <b>{format.duration(group.seconds)}</b>
                {/* No output counted after real work means none was recorded, not that nothing was written. */}
                {!(group.output === 0 && group.seconds > 0) && <> · {t("hero.out", { amount: format.compact(group.output) })}</>}
              </Text>
            </div>
          ))}
        </Stack>
      </Section>
    </div>
  );
};

/** One worker on an item, as a small chip in its model's colour. */
const Chip = ({ model, host }: Readonly<{ /** Null for an agent on its own default model. */ model: string | null; host: string }>) => {
  const { t } = useTranslation(NAMESPACES.runs);
  const { t: tAgents } = useTranslation(NAMESPACES.agents);
  return (
    <span className={classes.chip}>
      <span className={classes.chipDot} style={{ background: modelColourOf(model ?? host) }} />
      {model !== null && `${modelNameOf(model) ?? t("modelNotRecorded")} · `}
      {tAgents(`hosts.${host}`, { defaultValue: host })}
    </span>
  );
};

/** One item as a card: its state, who worked it and its own time; a click opens its receipt. */
const ItemCard = ({ shift, item, seconds, since, handovers, onOpen }: Readonly<{ shift: ShiftDetail; item: ShiftItem; seconds: number | undefined; since: string | undefined; /** Who left it and who took it over, a line for each. */ handovers: readonly string[]; onOpen: (receiptId: string) => void }>) => {
  const { t } = useTranslation(NAMESPACES.runs);
  const format = useFormat();
  const agents = shift.agents.filter((agent) => agent.itemId === item.id);
  const coordinator = crewOf(shift)[0];
  const coordinatorModel = shift.models.find((model) => coordinator?.hosts.includes(model.host));
  const atWork = agents.flatMap((agent) => agent.models.map((model) => ({ key: `${agent.id}-${model.model}`, model: model.model, host: model.host })));
  // Until someone is on it, an item shows who it is meant for; one left to the coordinator shows the coordinator.
  const planned = item.state === ITEM_STATES.open && item.builder !== null ? { model: item.builder.model ?? null, host: item.builder.host } : coordinatorModel;
  const workers = atWork.length > 0 || planned === undefined ? atWork : [{ key: "planned", model: planned.model, host: planned.host }];
  const { receiptId } = item;
  const working = item.state === ITEM_STATES.open && since !== undefined;
  const colour = working ? WORKING_COLOUR : ITEM_COLOURS[item.state];
  const body = (
    <>
      <Group justify="space-between">
        <Text size="xs" c="dimmed">
          {item.number}
        </Text>
        <Text size="xs" fw={600} c={colour}>
          {working ? t("item.working") : t(`item.${item.state}`)}
        </Text>
      </Group>
      <Text size="sm" fw={500} lineClamp={2}>
        <InlineText text={item.title} />
      </Text>
      <Group gap={6} wrap="wrap">
        {workers.map(({ key, model, host }) => (
          <Chip key={key} model={model} host={host} />
        ))}
        <Text size="xs" c="dimmed" ms="auto">
          {working ? t("item.since", { time: format.time(since) }) : format.duration(seconds)}
        </Text>
      </Group>
      {handovers.map((line) => (
        <Text key={line} size="xs" c="dimmed" data-testid="item-handover">
          {line}
        </Text>
      ))}
    </>
  );
  const look = { className: classNames(classes.card, surfaces.solid), style: { "--state-colour": colour }, "data-testid": "shift-item" };
  if (receiptId === null) {
    return (
      <Paper {...look} data-receipt="none">
        {body}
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

export const ItemCards = ({ shift, timeline, pace, onOpen }: Readonly<{ shift: ShiftDetail; timeline: TimelineResponse | undefined; pace: ShiftPace; onOpen: (receiptId: string) => void }>) => {
  const words = useDepartureWords();
  const changes = useMemo(() => (timeline === undefined ? null : departuresOf(shift, timeline)), [shift, timeline]);
  return (
    <div className={classes.cards}>
      {shift.items.map((item) => (
        <ItemCard
          key={item.id}
          shift={shift}
          item={item}
          seconds={pace.itemSeconds.get(item.id)}
          since={pace.workingSince.get(item.id)}
          handovers={changes === null ? [] : changes.departures.filter((departure) => departure.itemId === item.id).map((departure) => words(departure, changes.cast, item.number))}
          onOpen={onOpen}
        />
      ))}
    </div>
  );
};

/** The shift's moments in order, as the floor replays them: under each day, a time, a marked kind and what it was about. A decision's moment opens the decision. */
export const Moments = ({ shift, events, decisions, empty, onOpenDecision }: Readonly<{ shift: ShiftDetail; events: readonly TimelineEvent[]; decisions: ShiftDecisions; empty: string; onOpenDecision: OpensDecision }>) => {
  const { t } = useTranslation(NAMESPACES.runs);
  const format = useFormat();
  if (events.length === 0) return <StateView state={{ kind: "empty", message: empty }} />;
  const numberOf = (itemId: string | null) => shift.items.find((item) => item.id === itemId)?.number;
  return (
    <Paper className={classNames(classes.panel, surfaces.solid)}>
      <Stack gap="lg">
        {byDay(events).map(({ day, events: ofDay }) => (
          <section key={day} className={moments.day}>
            <Text component="h3" className={moments.dayHeading}>
              {ofDay[0] === undefined ? day : format.day(ofDay[0].at)}
            </Text>
            <ol className={moments.list}>
              {ofDay.map((event) => {
                const number = numberOf(event.itemId);
                const mark = MOMENT_MARKS[event.kind];
                const MarkIcon = mark.icon;
                const about = [event.left === null ? null : t(`floor.left.${event.left}`), event.said, event.title].filter((part) => part !== null).join(" · ");
                const decision = decisions.decisions.find((candidate) => candidate.id === event.decisionId);
                const words = about === "" ? (decision?.title ?? "") : about;
                return (
                  <Box component="li" key={event.id} className={moments.moment} __vars={{ "--mark": `var(--mantine-color-${mark.colour}-6)`, "--mark-soft": `var(--mantine-color-${mark.colour}-light)` }} data-kind={event.kind}>
                    <Text size="xs" c="dimmed" className={moments.time}>
                      {format.time(event.at)}
                    </Text>
                    <span className={moments.marker} aria-hidden>
                      <MarkIcon size={14} stroke={2} />
                    </span>
                    <div className={moments.body}>
                      <Group gap={8} wrap="nowrap">
                        <Text size="sm" fw={600} className={moments.kind}>
                          {t(`floor.kinds.${event.kind}`)}
                        </Text>
                        {number !== undefined && (
                          <Badge size="xs" variant="light" color="gray" style={{ flex: "none" }}>
                            {t("floor.item", { number })}
                          </Badge>
                        )}
                      </Group>
                      {words !== "" && decision === undefined && (
                        <Text size="sm" c="dimmed" lineClamp={2} title={plainText(parseInline(words))} className={moments.about}>
                          <Inlines inline={parseInline(words)} />
                        </Text>
                      )}
                      {decision !== undefined && (
                        <UnstyledButton className={moments.opens} title={plainText(parseInline(words))} onClick={() => { onOpenDecision(decision); }}>
                          <Text component="span" size="sm" lineClamp={2} className={moments.about}>
                            <Inlines inline={parseInline(words)} />
                          </Text>
                        </UnstyledButton>
                      )}
                      {decisions.missing.some(({ id }) => id === event.decisionId) && (
                        <Text size="xs" c="dimmed" data-testid="moment-missing">{t("decisionMissing")}</Text>
                      )}
                    </div>
                  </Box>
                );
              })}
            </ol>
          </section>
        ))}
      </Stack>
    </Paper>
  );
};
