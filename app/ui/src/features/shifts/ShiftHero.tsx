import { useHostName } from "@shared/agents/use-host-name";
import { scaledText, TYPE_SCALE } from "@core/theme";
import { AGENT_ROLES, SHIFT_STATES, type ShiftDetail } from "@contracts/shifts";
import { NAMESPACES } from "@core/constants";
import { Badge, Group, RingProgress, Stack, Text } from "@mantine/core";
import { useFormat } from "@shared/format";
import { Section } from "@shared/ui/Section";
import { IconBolt } from "@tabler/icons-react";
import { useTranslation } from "react-i18next";
import { ToldButton } from "@shared/told/ToldButton";
import { AgentLine } from "./AgentLine";
import { AgentsAtWork } from "./AgentsAtWork";
import { type AtWork, hasContext } from "./at-work";
import { useAgentName } from "./floor/agent-name";
import type { Cast } from "./floor/cast";
import { useWorkerName } from "./floor/FloorGlance";
import type { FloorWorker } from "./floor/replay";
import { useHelperName } from "./HelperLine";
import { InlineText } from "@shared/markdown/InlineText";
import { plainWords } from "@shared/markdown/parse";
import { ShiftFacts, ShiftWhen } from "./ShiftFacts";
import { helperGroups, neverWorked, type ShiftPace, workersOf } from "./shift-insights";
import { isDoneUnrecorded, standingOf } from "@shared/shifts/standing";
import { countMoved } from "./moved-work";
import surfaces from "@shared/ui/surfaces.module.css";
import classes from "./shift.module.css";

const PERCENT = 100;

/** Everyone at work on the shift at this moment: who each is and the item it holds, counted by role once they are several. */
const WorkingNow = ({ shift, work, cast }: Readonly<{ shift: ShiftDetail; work: AtWork; cast: Cast }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const workerName = useWorkerName();
  const agentName = useAgentName(cast);
  const helperName = useHelperName();
  const placeOf = (worker: FloorWorker): string => {
    const number = shift.items.find((item) => item.id === worker.itemId)?.number;
    return number === undefined ? workerName(worker) : t("floor.onItem", { who: workerName(worker), number });
  };
  const [only, ...others] = work.agents;
  // One agent is counted by its own line, and its model by the line under it.
  if (only !== undefined && only.helper === undefined && others.length === 0 && work.subagents === 0) {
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
          <Text component="li" key={worker.id} size="xs" miw={0} data-testid="agent-at-work">
            {[placeOf(worker), worker.helper === undefined ? agentName(worker, Number.MAX_SAFE_INTEGER) : helperName(worker.helper), ...(worker.helper?.itemId === null ? [t("helper.itemUnknown")] : [])].filter((part) => part !== null).join(" · ")}
            {worker.helper?.task != null && <Text component="div" size="xs" c="dimmed" truncate dir="auto" title={plainWords(worker.helper.task)} className={surfaces.ownWords}><InlineText text={worker.helper.task} /></Text>}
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

/** The shift at a glance: its items done and what is known of it, the time it took against one after another, and who worked it. */
export const ShiftHero = ({ projectId, shift, pace, work, cast, now }: Readonly<{ projectId: string; shift: ShiftDetail; pace: ShiftPace; work: AtWork; cast: Cast; /** To when an agent still at work is counted. */ now: number }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const hostName = useHostName();
  const workerName = useWorkerName();
  const format = useFormat();
  const total = shift.items.length;
  const done = shift.ticked;
  const crew = workersOf(shift);
  // The page of one agent tells of that agent alone.
  const helped = shift.parentId === null ? helperGroups(cast.helpers, now) : [];
  const longest = Math.max(1, ...crew.map((group) => group.seconds), ...helped.map((group) => group.seconds));
  const took = neverWorked(shift) ? null : pace.tookSeconds;
  const unrecorded = isDoneUnrecorded(shift);
  /** What stands where the time would, for a shift nobody worked. */
  const unworked = t(unrecorded ? "hero.noTime" : "hero.notStarted");
  const sequential = pace.oneAfterAnotherSeconds;
  // Two times that read the same have nothing to compare, whatever the seconds behind them say.
  const saving = took !== null && sequential !== null && sequential > took && format.duration(sequential) !== format.duration(took) ? 1 - took / sequential : null;
  const roleSaid = shift.role === AGENT_ROLES.coordinator ? t("hero.coordinator") : workerName(shift);
  const left = countMoved(shift);
  const leftSaid = (): string => {
    if (left.moved > 0) return t("hero.moved", { done: format.number(done), moved: format.number(left.moved) });
    return left.open === 0 && left.stopped === 0 && shift.closed === 0 ? t("hero.allDone") : t("hero.toGo", { count: left.open });
  };
  // The figure says how many are open, unless it says how many moved; a stopped one always needs its own word.
  const saysRest = left.stopped > 0 || (left.moved > 0 && left.open > 0);
  return (
    <div className={classes.hero}>
      {shift.parentId === null ? (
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
              {shift.closed > 0 && (
                <Text size="sm" c="dimmed">
                  {t("hero.closed", { number: shift.closed })}
                </Text>
              )}
            </Stack>
          </Group>
          <ShiftFacts shift={shift} />
        </Section>
      ) : (
        <Section title={t("hero.agent")}>
          <AgentLine projectId={projectId} agent={shift} parentId={shift.parentId} />
          <ShiftFacts shift={shift} />
        </Section>
      )}
      <Section title={t("hero.time")}>
        <Text fz={scaledText(TYPE_SCALE.figure)} fw={600}>
          {neverWorked(shift) ? unworked : format.duration(took)}
        </Text>
        {took !== null && standingOf(shift) === SHIFT_STATES.ended && (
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
        <ShiftWhen shift={shift} pace={pace} />
      </Section>
      <Section title={t("hero.agents")}>
        <Stack gap="sm">
          {shift.role === AGENT_ROLES.coordinator && shift.state === SHIFT_STATES.armed && <WorkingNow shift={shift} work={work} cast={cast} />}
          {crew.length + helped.length === 0 && shift.state !== SHIFT_STATES.armed && (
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
                  {format.names(group.hosts.map(hostName))}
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
          {helped.map((group) => (
            <div key={group.key} className={classes.agent} data-testid="helper-group">
              <Group gap={8} wrap="nowrap">
                <span className={classes.swatch} style={{ background: group.colour }} />
                <Text fw={600} truncate dir="auto">
                  {group.name ?? hostName(group.host)}
                </Text>
                <Text size="xs" c="dimmed" truncate>
                  {[...(group.name === null ? [] : [hostName(group.host)]), t("atWork.roles.helper", { count: group.helpers })].join(" · ")}
                </Text>
              </Group>
              <div className={classes.track}>
                <div className={classes.fill} style={{ width: `${String((group.seconds / longest) * PERCENT)}%`, background: group.colour }} />
              </div>
              <Text size="sm" style={{ fontVariantNumeric: "tabular-nums", whiteSpace: "nowrap" }}>
                <b>{format.duration(group.seconds)}</b> · {group.tokens === null ? t("helper.tokensUnknown") : t("receiptCard.usage", { tokens: format.compact(group.tokens) })}
              </Text>
            </div>
          ))}
        </Stack>
        {hasContext(shift) && (
          <div className={classes.foot}>
            <ToldButton of={{ projectId, shiftId: shift.id }} />
          </div>
        )}
      </Section>
    </div>
  );
};
