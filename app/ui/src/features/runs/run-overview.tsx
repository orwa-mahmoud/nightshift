import type { ItemState, RunDetail, RunItem } from "@contracts/runs";
import { ITEM_STATES } from "@contracts/runs";
import type { TimelineEvent } from "@contracts/timeline";
import { classNames } from "@core/class-names";
import { NAMESPACES } from "@core/constants";
import { Badge, Group, Paper, RingProgress, Stack, Text, Tooltip } from "@mantine/core";
import { useFormat } from "@shared/format";
import { modelColourOf, modelNameOf } from "@shared/models/models";
import { StateView } from "@shared/ui/StateView";
import surfaces from "@shared/ui/surfaces.module.css";
import { IconBolt, IconCalendarTime, IconGavel, IconUsers } from "@tabler/icons-react";
import { useTranslation } from "react-i18next";
import { crewOf, type RunPace } from "./run-insights";
import classes from "./run.module.css";

const ITEM_COLOURS: Readonly<Record<ItemState, string>> = {
  [ITEM_STATES.open]: "var(--mantine-color-gray-5)",
  [ITEM_STATES.ticked]: "var(--mantine-color-teal-6)",
  [ITEM_STATES.stopped]: "var(--mantine-color-orange-6)",
};

const PERCENT = 100;

/** Who worked the run, its time window and its decisions, in one line under its name. */
export const RunMeta = ({ run, pace }: Readonly<{ run: RunDetail; pace: RunPace }>) => {
  const { t } = useTranslation(NAMESPACES.runs);
  const { t: tAgents } = useTranslation(NAMESPACES.agents);
  const format = useFormat();
  const crew = crewOf(run);
  const host = (name: string) => tAgents(`hosts.${name}`, { defaultValue: name });
  const coordinatorHosts = crew[0]?.hosts.map(host).join(", ") ?? "";
  const helperHosts = [...new Set(crew.slice(1).flatMap((group) => group.hosts))].map(host).join(", ");
  const decisions = pace.decisionsParked;
  return (
    <Group gap="lg" c="dimmed">
      {pace.startAt !== null && pace.endAt !== null && (
        <Group gap={6}>
          <IconCalendarTime size={14} />
          <Text size="sm">
            {format.dateTime(pace.startAt)} → {format.dateTime(pace.endAt)}
          </Text>
        </Group>
      )}
      {coordinatorHosts !== "" && (
        <Group gap={6}>
          <IconUsers size={14} />
          <Text size="sm">
            {t("meta.crew", { coordinator: coordinatorHosts })}
            {helperHosts !== "" && ` · ${t("meta.helpers", { hosts: helperHosts })}`}
          </Text>
        </Group>
      )}
      {decisions > 0 && (
        <Group gap={6}>
          <IconGavel size={14} />
          <Text size="sm">{t("meta.decisions", { answered: Math.min(pace.decisionsAnswered, decisions), total: decisions })}</Text>
        </Group>
      )}
    </Group>
  );
};

const Panel = ({ label, children }: Readonly<{ label: string; children: React.ReactNode }>) => (
  <Paper className={classNames(classes.panel, surfaces.glass)}>
    <Text className={classes.label}>{label}</Text>
    {children}
  </Paper>
);

/** The run at a glance: its items done, the time it took against one after another, and who worked it. */
export const RunHero = ({ run, pace }: Readonly<{ run: RunDetail; pace: RunPace }>) => {
  const { t } = useTranslation(NAMESPACES.runs);
  const { t: tAgents } = useTranslation(NAMESPACES.agents);
  const format = useFormat();
  const total = run.items.length;
  const done = run.ticked;
  const crew = crewOf(run);
  const longest = Math.max(1, ...crew.map((group) => group.seconds));
  const took = pace.tookSeconds;
  const sequential = pace.oneAfterAnotherSeconds;
  const saving = took !== null && sequential !== null && sequential > took ? 1 - took / sequential : null;
  return (
    <div className={classes.hero}>
      <Panel label={t("hero.items")}>
        <Group gap="lg" mt={6} wrap="nowrap">
          <RingProgress
            size={92}
            thickness={10}
            roundCaps
            sections={total === 0 ? [] : [{ value: (done / total) * PERCENT, color: "teal" }]}
            label={
              <Text ta="center" fw={700} fz={20}>
                {done}
              </Text>
            }
          />
          <Stack gap={2}>
            <Text fz={26} fw={600}>
              {run.open === 0 && run.stopped === 0 ? t("hero.allDone") : t("hero.toGo", { count: run.open })}
            </Text>
            <Text size="sm" c="dimmed">
              {t("hero.ticked", { ticked: done, total })}
            </Text>
            <Text size="sm" c="dimmed">
              {t("hero.rest", { stopped: run.stopped, open: run.open })}
            </Text>
          </Stack>
        </Group>
      </Panel>
      <Panel label={t("hero.time")}>
        <Text fz={28} fw={600} mt={4}>
          {format.duration(took)}
        </Text>
        {pace.peak > 1 && (
          <Text size="sm" c="dimmed">
            {t("hero.atOnce", { count: pace.peak })}
          </Text>
        )}
        {took !== null && sequential !== null && (
          <div className={classes.compare} style={{ marginTop: 10 }}>
            <Text size="xs">{t("hero.sideBySide")}</Text>
            <div className={classes.track}>
              <div className={classes.fill} style={{ width: `${String(Math.min(PERCENT, (took / Math.max(took, sequential)) * PERCENT))}%`, background: "var(--mantine-primary-color-filled)" }} />
            </div>
            <Text size="xs">{format.duration(took)}</Text>
            <Text size="xs">{t("hero.oneAfterAnother")}</Text>
            <div className={classes.track}>
              <div className={classes.fill} style={{ width: `${String((sequential / Math.max(took, sequential)) * PERCENT)}%`, background: "var(--mantine-color-indigo-2)" }} />
            </div>
            <Text size="xs">{format.duration(sequential)}</Text>
          </div>
        )}
        {saving !== null && (
          <Badge mt="sm" color="teal" variant="light" leftSection={<IconBolt size={12} />}>
            {t("hero.saved", { percent: format.percent(saving) })}
          </Badge>
        )}
      </Panel>
      <Panel label={t("hero.agents")}>
        <Stack gap="sm" mt={8}>
          {crew.map((group) => (
            <div key={group.key} className={classes.agent} data-testid="crew-group">
              <Group gap={8} wrap="nowrap">
                <span className={classes.swatch} style={{ background: group.colour }} />
                <Text fw={600} truncate>
                  {group.name ?? t("modelNotRecorded")}
                </Text>
                <Text size="xs" c="dimmed" truncate>
                  {group.hosts.map((host) => tAgents(`hosts.${host}`, { defaultValue: host })).join(", ")}
                  {group.helpers > 0 ? ` ×${format.number(group.helpers)}` : ` · ${t("hero.coordinator")}`}
                </Text>
              </Group>
              <div className={classes.track}>
                <div className={classes.fill} style={{ width: `${String((group.seconds / longest) * PERCENT)}%`, background: group.colour }} />
              </div>
              <Text size="sm" style={{ fontVariantNumeric: "tabular-nums", whiteSpace: "nowrap" }}>
                <b>{format.duration(group.seconds)}</b> · {t("hero.out", { amount: format.compact(group.output) })}
              </Text>
            </div>
          ))}
        </Stack>
      </Panel>
    </div>
  );
};

/** One worker on an item, as a small chip in its model's colour. */
const Chip = ({ model, host }: Readonly<{ model: string; host: string }>) => {
  const { t } = useTranslation(NAMESPACES.runs);
  const { t: tAgents } = useTranslation(NAMESPACES.agents);
  return (
    <span className={classes.chip}>
      <span className={classes.chipDot} style={{ background: modelColourOf(model) }} />
      {modelNameOf(model) ?? t("modelNotRecorded")} · {tAgents(`hosts.${host}`, { defaultValue: host })}
    </span>
  );
};

/** One item as a card: its state, who worked it and its own time; a click opens its receipt. */
const ItemCard = ({ run, item, seconds, onOpen }: Readonly<{ run: RunDetail; item: RunItem; seconds: number | undefined; onOpen: (receiptId: string) => void }>) => {
  const { t } = useTranslation(NAMESPACES.runs);
  const format = useFormat();
  const helpers = run.helpers.filter((helper) => helper.itemId === item.id);
  const coordinator = crewOf(run)[0];
  const coordinatorModel = run.models.find((model) => coordinator?.hosts.includes(model.host));
  const card = (
    <Paper
      className={classNames(classes.card, surfaces.solid)}
      style={{ "--state-colour": ITEM_COLOURS[item.state] }}
      data-receipt={item.receiptId === null ? "none" : "some"}
      onClick={() => { if (item.receiptId !== null) onOpen(item.receiptId); }}
      data-testid="run-item"
    >
      <Group justify="space-between">
        <Text size="xs" c="dimmed">
          {item.number}
        </Text>
        <Text size="xs" fw={600} c={ITEM_COLOURS[item.state]}>
          {t(`item.${item.state}`)}
        </Text>
      </Group>
      <Text size="sm" fw={500} lineClamp={2}>
        {item.title}
      </Text>
      <Group gap={6} wrap="wrap">
        {helpers.flatMap((helper) => helper.models.map((model) => <Chip key={`${helper.id}-${model.model}`} model={model.model} host={model.host} />))}
        {coordinatorModel !== undefined && <Chip model={coordinatorModel.model} host={coordinatorModel.host} />}
        <Text size="xs" c="dimmed" ms="auto">
          {seconds === undefined ? "—" : format.duration(seconds)}
        </Text>
      </Group>
    </Paper>
  );
  return item.receiptId === null ? card : <Tooltip label={t("actions.openReceipt")}>{card}</Tooltip>;
};

export const ItemCards = ({ run, pace, onOpen }: Readonly<{ run: RunDetail; pace: RunPace; onOpen: (receiptId: string) => void }>) => (
  <div className={classes.cards}>
    {run.items.map((item) => (
      <ItemCard key={item.id} run={run} item={item} seconds={pace.itemSeconds.get(item.id)} onOpen={onOpen} />
    ))}
  </div>
);

/** The run's moments in order, as the floor replays them. */
export const Moments = ({ run, events, empty }: Readonly<{ run: RunDetail; events: readonly TimelineEvent[]; empty: string }>) => {
  const { t } = useTranslation(NAMESPACES.runs);
  const format = useFormat();
  if (events.length === 0) return <StateView state={{ kind: "empty", message: empty }} />;
  const numberOf = (itemId: string | null) => run.items.find((item) => item.id === itemId)?.number;
  return (
    <Paper className={classNames(classes.panel, surfaces.solid)}>
      <Stack gap={6}>
        {events.map((event) => {
          const number = numberOf(event.itemId);
          return (
            <Group key={event.id} gap="md" wrap="nowrap">
              <Text size="sm" c="dimmed" w={190} style={{ flex: "none", fontVariantNumeric: "tabular-nums" }}>
                {format.dateTime(event.at)}
              </Text>
              <Text size="sm" fw={500}>
                {t(`floor.kinds.${event.kind}`)}
              </Text>
              <Text size="sm" c="dimmed" truncate>
                {[number === undefined ? null : t("floor.item", { number }), event.title].filter((part) => part !== null).join(" · ")}
              </Text>
            </Group>
          );
        })}
      </Stack>
    </Paper>
  );
};
