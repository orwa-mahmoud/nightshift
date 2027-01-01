import { AGENT_ALERTS, ALERT_AFTER_MAX, ALERT_KINDS, ALERT_SHOWS, type AlertKind, type AlertLimits, type AlertRule } from "@contracts/alerts";
import { NAMESPACES } from "@core/constants";
import { Button, CloseButton, Group, Menu, SegmentedControl, Stack, Switch, Text } from "@mantine/core";
import { useAgentsOverview } from "@shared/agents/use-agents";
import { useHostName } from "@shared/agents/use-host-name";
import { isWholeWithin } from "@shared/hooks/use-saved-number";
import { canNotify } from "@shared/notify";
import { useAlertSettings, useChangeAlerts } from "@shared/settings/use-settings";
import { Section } from "@shared/ui/Section";
import { StateView } from "@shared/ui/StateView";
import { type ReactNode, useId, useState } from "react";
import { useTranslation } from "react-i18next";
import { canStand, isFalling, unitBytes, unitOf } from "./alert-limits";
import { SaveProblem, SettingNumber } from "./SettingInputs";
import { SettingRow } from "./SettingRow";

const KINDS = Object.values(ALERT_KINDS);
const SHOWS = Object.values(ALERT_SHOWS);
const LIMITS = ["notice", "warning"] as const;
/** A limit is typed to this many decimals. */
const DECIMALS = 2;

/** A box with its own name above it, read after the name of what it belongs to. */
const Named = ({ of, name, children }: Readonly<{ of: string; name: string; children: (labelId: string) => ReactNode }>) => {
  const own = useId();
  return (
    <Stack gap={2}>
      <Text id={own} size="xs" c="dimmed">{name}</Text>
      {children(`${of} ${own}`)}
    </Stack>
  );
};

/** The two limits of a kind, or of one agent within it, each saved by itself and held to its side of the other. */
const LimitBoxes = ({ kind, of, limits, saving, onSave }: Readonly<{ kind: AlertKind; of: string; limits: AlertLimits; saving: boolean; onSave: (limits: AlertLimits) => void }>) => {
  const { t } = useTranslation(NAMESPACES.settings);
  const unit = unitBytes(kind);
  const edge = isFalling(kind) ? "below" : "from";
  const unitName = t(`alerts.units.${unitOf(kind)}`);
  return (
    <Group gap="md" align="flex-start">
      {LIMITS.map((limit) => {
        const next = (amount: number): AlertLimits => ({ ...limits, [limit]: Math.round(amount * unit) });
        return (
          <Named key={limit} of={of} name={t(`alerts.${edge}.${limit}`)}>
            {(labelId) => (
              <SettingNumber
                labelId={labelId}
                value={Number((limits[limit] / unit).toFixed(DECIMALS))}
                saving={saving}
                takes={(amount): amount is number => amount !== null && canStand(kind, next(amount))}
                needs={t("alerts.needs")}
                onSave={(amount) => { onSave(next(amount)); }}
                suffix={` ${unitName}`}
                min={0}
                decimalScale={DECIMALS}
              />
            )}
          </Named>
        );
      })}
    </Group>
  );
};

/** The agents with limits of their own, and the way to give another one its own. */
const OwnLimits = ({ kind, rule, of, saving, onSave }: Readonly<{ kind: AlertKind; rule: AlertRule; of: string; saving: boolean; onSave: (agent: string, limits: AlertLimits | null) => void }>) => {
  const { t } = useTranslation(NAMESPACES.settings);
  const nameOf = useHostName();
  const hosts = useAgentsOverview().data?.hosts ?? [];
  const without = hosts.filter((host) => rule.agents[host] === undefined);
  return (
    <>
      {Object.entries(rule.agents).map(([agent, limits]) => (
        <Stack key={agent} gap={4} data-testid="own-limits" data-agent={agent}>
          <Group gap={4}>
            <Text id={`${of}-${agent}`} size="sm" fw={500}>{nameOf(agent)}</Text>
            <CloseButton size="sm" disabled={saving} aria-label={t("alerts.own.remove", { agent: nameOf(agent) })} onClick={() => { onSave(agent, null); }} />
          </Group>
          <LimitBoxes kind={kind} of={`${of} ${of}-${agent}`} limits={limits} saving={saving} onSave={(next) => { onSave(agent, next); }} />
        </Stack>
      ))}
      {without.length > 0 && (
        <Menu position="bottom-start" withinPortal>
          <Menu.Target>
            <Button variant="subtle" size="compact-sm" w="fit-content">{t("alerts.own.add")}</Button>
          </Menu.Target>
          <Menu.Dropdown>
            {without.map((host) => (
              <Menu.Item key={host} onClick={() => { onSave(host, { notice: rule.notice, warning: rule.warning }); }}>{nameOf(host)}</Menu.Item>
            ))}
          </Menu.Dropdown>
        </Menu>
      )}
    </>
  );
};

const hasOwn = (kind: AlertKind): boolean => (AGENT_ALERTS as readonly AlertKind[]).includes(kind);

/** What can be changed of one kind: a limit of one agent goes with `null`. */
type RuleChange = Partial<Omit<AlertRule, "agents">> & { agents?: Record<string, AlertLimits | null> };

/** One kind: whether it tells, from which figures, after how long, and what one agent has of its own. */
const KindRow = ({ kind, rule, saving, onSet }: Readonly<{ kind: AlertKind; rule: AlertRule; saving: boolean; onSet: (change: RuleChange) => void }>) => {
  const { t } = useTranslation(NAMESPACES.settings);
  const { t: tRoom } = useTranslation(NAMESPACES.controlRoom);
  const { after } = rule;
  return (
    <SettingRow label={tRoom(`alerts.kinds.${kind}`)} hint={t(`alerts.hints.${kind}`)} alignTop>
      {(labelId) => (
        <Stack gap="sm" data-testid="alert-rule" data-kind={kind}>
          <SegmentedControl fullWidth aria-labelledby={labelId} value={rule.shows} onChange={(shows) => { onSet({ shows }); }} data={SHOWS.map((value) => ({ value, label: t(`alerts.shows.${value}`) }))} />
          {rule.shows !== ALERT_SHOWS.off && (
            <>
              <LimitBoxes kind={kind} of={labelId} limits={rule} saving={saving} onSave={({ notice, warning }) => { onSet({ notice, warning }); }} />
              {after !== undefined && (
                <Named of={labelId} name={t(kind === ALERT_KINDS.idleAgent ? "alerts.after.hours" : "alerts.after.days")}>
                  {(afterId) => (
                    <SettingNumber labelId={afterId} value={after} saving={saving} takes={isWholeWithin(1, ALERT_AFTER_MAX)} needs={t("alerts.after.needs", { max: ALERT_AFTER_MAX })} onSave={(value) => { onSet({ after: value }); }} min={1} allowDecimal={false} />
                  )}
                </Named>
              )}
              {hasOwn(kind) && <OwnLimits kind={kind} rule={rule} of={labelId} saving={saving} onSave={(agent, limits) => { onSet({ agents: { [agent]: limits } }); }} />}
            </>
          )}
        </Stack>
      )}
    </SettingRow>
  );
};

/** What the control room tells the person of by itself: for each kind whether, from which figures and after how long, and whether the browser tells a warning too. */
export const AlertsSection = () => {
  const { t } = useTranslation(NAMESPACES.settings);
  const alerts = useAlertSettings();
  const change = useChangeAlerts();
  const [isRefused, setRefused] = useState(false);
  const notify = async (on: boolean) => {
    const allowed = !on || (canNotify() && (await Notification.requestPermission()) === "granted");
    setRefused(!allowed);
    if (allowed) change.mutate({ notify: on });
  };
  return (
    <Section title={t("alerts.title")}>
      {KINDS.map((kind) => (
        <KindRow key={kind} kind={kind} rule={alerts.kinds[kind]} saving={change.isPending} onSet={(rule) => { change.mutate({ kinds: { [kind]: rule } }); }} />
      ))}
      <SettingRow label={t("alerts.notify.label")} hint={t("alerts.notify.hint")}>
        {(labelId) => <Switch aria-labelledby={labelId} checked={alerts.notify} onChange={(event) => { void notify(event.currentTarget.checked); }} />}
      </SettingRow>
      {isRefused && <StateView state={{ kind: "failed", message: t("alerts.notify.refused") }} />}
      <SaveProblem error={change.error} />
    </Section>
  );
};
