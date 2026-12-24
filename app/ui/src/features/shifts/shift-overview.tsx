import { scaledText, TYPE_SCALE } from "@core/theme";
import type { CarriedRecord, ItemState, ShiftDetail, ShiftItem } from "@contracts/shifts";
import { AGENT_ROLES, BRANCH_NAMED_BY, ITEM_STATES, SHIFT_PLACES, SHIFT_STATES, SHIFT_WATCH } from "@contracts/shifts";
import type { TimelineEvent, TimelineResponse } from "@contracts/timeline";
import { parseInline, plainText } from "@shared/markdown/parse";
import { classNames } from "@core/class-names";
import { NAMESPACES } from "@core/constants";
import { Badge, Box, Group, Paper, RingProgress, Stack, Text, Tooltip, UnstyledButton } from "@mantine/core";
import type { OpensDecision } from "@shared/decisions/DecisionCard";
import { useFormat } from "@shared/format";
import { modelColourOf, modelNameOf } from "@shared/models/models";
import { Section } from "@shared/ui/Section";
import { CardTitle, OpenableCard } from "@shared/table/CardTitle";
import { StateView } from "@shared/ui/StateView";
import surfaces from "@shared/ui/surfaces.module.css";
import { IconArchive, IconBolt, IconCalendarTime, IconEye, IconEyeOff, IconGavel, IconGitBranch } from "@tabler/icons-react";
import { useMemo } from "react";
import { useTranslation } from "react-i18next";
import { AgentsAtWork } from "./AgentsAtWork";
import type { AtWork } from "./at-work";
import { figureAt, useAgentName } from "./floor/agent-name";
import type { Cast } from "./floor/cast";
import { useWorkerName } from "./floor/FloorGlance";
import type { FloorWorker } from "./floor/replay";
import { crewOf, neverWorked, type ShiftPace, workersOf } from "./shift-insights";
import { isDoneUnrecorded } from "@shared/shifts/standing";
import { departuresOf, useDepartureWords } from "./floor/departures";
import { byDay, markOfMoment } from "./moments";
import type { ShiftDecisions } from "./shift-decisions";
import { countMoved, movedItems } from "./moved-work";
import { MovedToDrafts } from "./MovedToDrafts";
import moments from "./moments.module.css";
import classes from "./shift.module.css";
import { InlineText } from "@shared/markdown/InlineText";

/** The colour each state of an item is shown in, by its name. */
export const ITEM_COLOURS: Readonly<Record<ItemState, string>> = {
  [ITEM_STATES.open]: "gray",
  [ITEM_STATES.ticked]: "teal",
  [ITEM_STATES.stopped]: "orange",
};

/** An open item that has started and is not done yet. */
const WORKING_COLOUR = "blue";

/** An item that became a draft of the project when its shift was archived. */
const MOVED_COLOUR = "indigo";

const PERCENT = 100;

/** When the shift ran, its branch, its watchman and its decisions, in one line under its name. */
export const ShiftMeta = ({ shift, pace }: Readonly<{ shift: ShiftDetail; pace: ShiftPace }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const { t: tAgents } = useTranslation(NAMESPACES.agents);
  const format = useFormat();
  const host = (name: string) => tAgents(`hosts.${name}`, { defaultValue: name });
  const decisions = pace.decisionsParked;
  return (
    <Group gap="lg" c="dimmed">
      {pace.startAt !== null && pace.endAt !== null && !neverWorked(shift) && (
        <Group gap={6}>
          <IconCalendarTime size={14} />
          <Text size="sm">
            {shift.state === SHIFT_STATES.armed && shift.gone === undefined ? t("item.since", { time: format.dateTime(pace.startAt) }) : format.range(pace.startAt, pace.endAt)}
          </Text>
        </Group>
      )}
      {shift.place === SHIFT_PLACES.filed && (
        <Group gap={6} data-testid="archived">
          <IconArchive size={14} />
          <Text size="sm">{shift.filedOn === null ? t("archived") : t("filed", { date: format.calendarDate(shift.filedOn) })}</Text>
        </Group>
      )}
      {shift.branch !== undefined && (
        <Group gap={6} wrap="nowrap" miw={0} data-testid="shift-branch">
          <IconGitBranch size={14} style={{ flex: "none" }} />
          <Text size="sm" style={{ overflowWrap: "anywhere" }}>
            {t("meta.branch")} <bdi dir="ltr">{shift.branch.name}</bdi>
            {shift.branch.namedBy === BRANCH_NAMED_BY.default && ` · ${t("meta.branchDefault")}`}
          </Text>
        </Group>
      )}
      {shift.watchman !== undefined && (
        <Group gap={6} data-testid="shift-watchman">
          <IconEye size={14} />
          <Text size="sm">{t("meta.watchman", { agent: host(shift.watchman.host), minutes: shift.watchman.everyMinutes })}</Text>
        </Group>
      )}
      {shift.watch === SHIFT_WATCH.off && (
        <Group gap={6} data-testid="shift-watchman">
          <IconEyeOff size={14} />
          <Text size="sm">{t("meta.watchmanOff")}</Text>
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

/** Everyone at work on the shift at this moment: who each is and the item it holds, counted by role once they are several. */
const WorkingNow = ({ shift, work, cast }: Readonly<{ shift: ShiftDetail; work: AtWork; cast: Cast }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const workerName = useWorkerName();
  const agentName = useAgentName(cast);
  const placeOf = (worker: FloorWorker): string => {
    const number = shift.items.find((item) => item.id === worker.itemId)?.number;
    return number === undefined ? workerName(worker) : t("floor.onItem", { who: workerName(worker), number });
  };
  const [only, ...others] = work.agents;
  // One agent is counted by its own line, and its model by the line under it.
  if (only !== undefined && others.length === 0 && work.subagents === 0) {
    return (
      <Text size="sm" data-testid="agent-at-work">
        {placeOf(only)}
      </Text>
    );
  }
  return (
    <Stack gap={6}>
      <AgentsAtWork work={work} />
      <Stack component="ul" gap={2} m={0} p={0} ps={22} style={{ listStyle: "none" }}>
        {work.agents.map((worker) => (
          <Text component="li" key={worker.id} size="xs" data-testid="agent-at-work">
            {[placeOf(worker), agentName(worker, Number.MAX_SAFE_INTEGER)].filter((part) => part !== null).join(" · ")}
          </Text>
        ))}
        {work.subagents > 0 && (
          <Text component="li" size="xs" c="dimmed">
            {t("atWork.itemUnknown")}
          </Text>
        )}
      </Stack>
    </Stack>
  );
};

/** The shift at a glance: its items done, the time it took against one after another, and who worked it. */
export const ShiftHero = ({ shift, pace, work, cast }: Readonly<{ shift: ShiftDetail; pace: ShiftPace; work: AtWork; cast: Cast }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const { t: tAgents } = useTranslation(NAMESPACES.agents);
  const workerName = useWorkerName();
  const format = useFormat();
  const total = shift.items.length;
  const done = shift.ticked;
  const crew = workersOf(shift);
  const longest = Math.max(1, ...crew.map((group) => group.seconds));
  const took = neverWorked(shift) ? null : pace.tookSeconds;
  const unrecorded = isDoneUnrecorded(shift) || shift.elsewhere !== undefined;
  /** What stands where the time would, for a shift nobody worked. */
  const unworked = t(unrecorded ? "hero.noTime" : "hero.notStarted");
  const sequential = pace.oneAfterAnotherSeconds;
  // Two times that read the same have nothing to compare, whatever the seconds behind them say.
  const saving = took !== null && sequential !== null && sequential > took && format.duration(sequential) !== format.duration(took) ? 1 - took / sequential : null;
  const roleSaid = shift.role === AGENT_ROLES.coordinator ? t("hero.coordinator") : workerName(shift);
  const left = countMoved(shift);
  const leftSaid = (): string => {
    if (left.moved > 0) return t("hero.moved", { done: format.number(done), moved: format.number(left.moved) });
    return left.open === 0 && left.stopped === 0 ? t("hero.allDone") : t("hero.toGo", { count: left.open });
  };
  // The figure says how many are open, unless it says how many moved; a stopped one always needs its own word.
  const saysRest = left.stopped > 0 || (left.moved > 0 && left.open > 0);
  return (
    <div className={classes.hero}>
      {shift.parentId === null && (
        <Section title={t("hero.items")}>
          <Group gap="lg" wrap="nowrap">
            <RingProgress
              size={92}
              thickness={10}
              roundCaps
              sections={total === 0 ? [] : [{ value: (done / total) * PERCENT, color: "teal" }]}
              label={
                <Text ta="center" fw={700} fz="lg" aria-label={t("hero.ticked", { ticked: done, total })}>
                  <bdi dir="ltr">{`${format.number(done)}/${format.number(total)}`}</bdi>
                </Text>
              }
            />
            <Stack gap={2}>
              <Text fz={scaledText(TYPE_SCALE.figure)} fw={600}>
                {total === 0 ? t("hero.noItems") : leftSaid()}
              </Text>
              {saysRest && (
                <Text size="sm" c="dimmed">
                  {t("hero.rest", { stopped: left.stopped, open: left.open })}
                </Text>
              )}
            </Stack>
          </Group>
        </Section>
      )}
      <Section title={t("hero.time")}>
        <Text fz={scaledText(TYPE_SCALE.figure)} fw={600}>
          {neverWorked(shift) ? unworked : format.duration(took)}
        </Text>
        {took !== null && shift.state === SHIFT_STATES.ended && (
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
          {shift.role === AGENT_ROLES.coordinator && shift.state === SHIFT_STATES.armed && <WorkingNow shift={shift} work={work} cast={cast} />}
          {crew.length === 0 && shift.state !== SHIFT_STATES.armed && (
            <Text size="sm" c="dimmed">
              {t(unrecorded ? "hero.noAgentRecorded" : "hero.noAgent")}
            </Text>
          )}
          {crew.map((group) => (
            <div key={group.key} className={classes.agent} data-testid="crew-group">
              <Group gap={8} wrap="nowrap">
                <span className={classes.swatch} style={{ background: group.colour }} />
                <Text fw={600} truncate dir="auto">
                  {group.name ?? t("modelNotRecorded")}
                </Text>
                <Text size="xs" c="dimmed" truncate>
                  {group.hosts.map((host) => tAgents(`hosts.${host}`, { defaultValue: host })).join(", ")}
                  {group.agents > 0 ? ` ×${format.number(group.agents)}` : ` · ${roleSaid}`}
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
  const stateColour = working ? WORKING_COLOUR : ITEM_COLOURS[item.state];
  const colour = draft === undefined ? stateColour : MOVED_COLOUR;
  const body = (
    <>
      <Group justify="space-between">
        <Text size="xs" c="dimmed">
          {item.number}
        </Text>
        {draft === undefined ? (
          <Text size="xs" fw={600} c={colour}>
            {working ? t("item.working") : t(`item.${item.state}`)}
          </Text>
        ) : (
          <MovedToDrafts projectId={projectId} draft={draft} />
        )}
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
  const look = { className: classNames(classes.card, opensByTitle ? classes.opensByTitle : undefined, surfaces.solid), style: { "--state-colour": `var(--mantine-color-${colour}-6)` }, "data-testid": "shift-item" };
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

/** The shift's moments in order, as the floor replays them: under each day, a time, a marked kind and what it was about. A decision's moment opens the decision. */
export const Moments = ({ shift, events, decisions, empty, onOpenDecision }: Readonly<{ shift: ShiftDetail; events: readonly TimelineEvent[]; decisions: ShiftDecisions; empty: string; onOpenDecision: OpensDecision }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const format = useFormat();
  const workerName = useWorkerName();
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
                const mark = markOfMoment(event);
                const MarkIcon = mark.icon;
                const about = [event.left === null ? null : t(`floor.left.${event.left}`), event.said, event.title].filter((part) => part !== null).join(" · ");
                const decision = decisions.decisions.find((candidate) => candidate.id === event.decisionId);
                const words = about === "" ? (decision?.title ?? "") : about;
                return (
                  <Box component="li" key={event.id} className={moments.moment} __vars={{ "--mark": `var(--mantine-color-${mark.colour}-6)`, "--mark-words": `var(--mantine-color-${mark.colour}-text)`, "--mark-soft": `var(--mantine-color-${mark.colour}-light)` }} data-kind={event.kind}>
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
                        {event.role !== null && (
                          <Text size="sm" style={{ flex: "none" }} data-testid="moment-agent">
                            {workerName({ role: event.role, number: event.number })}
                          </Text>
                        )}
                        {number !== undefined && (
                          <Badge size="xs" variant="light" color="gray" style={{ flex: "none" }}>
                            {t("floor.item", { number })}
                          </Badge>
                        )}
                      </Group>
                      {words !== "" && decision === undefined && (
                        <Text size="sm" c="dimmed" lineClamp={2} dir="auto" title={plainText(parseInline(words))} className={classNames(surfaces.ownWords, moments.about)}>
                          <InlineText text={words} />
                        </Text>
                      )}
                      {decision !== undefined && (
                        <UnstyledButton className={moments.opens} title={plainText(parseInline(words))} onClick={() => { onOpenDecision(decision); }}>
                          <Text component="span" size="sm" lineClamp={2} dir="auto" className={classNames(surfaces.ownWords, moments.about)}>
                            <InlineText text={words} />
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
