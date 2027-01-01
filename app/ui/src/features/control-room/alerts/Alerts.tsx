import { ALERT_LEVELS, type AlertKind, ASIDE_DAYS, type ControlAlert } from "@contracts/alerts";
import { NAMESPACES } from "@core/constants";
import { ActionIcon, Anchor, Button, Group, Menu, Stack, Text, VisuallyHidden } from "@mantine/core";
import { useHostName } from "@shared/agents/use-host-name";
import { useClick } from "@shared/catalog/use-click";
import { useFormat } from "@shared/format";
import { ALERTS_GROUP, SETTINGS_GROUP_PARAM, SETTINGS_PATH } from "@shared/more-pages";
import { QueryState } from "@shared/ui/QueryState";
import { Section } from "@shared/ui/Section";
import { StateView } from "@shared/ui/StateView";
import { IconAlertTriangle, IconCheck, IconEyeOff, IconInfoCircle } from "@tabler/icons-react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";
import { AlertActions, BRING_BACK_KEY, PUT_ASIDE_KEY } from "./AlertActions";
import { alertPath } from "./alert-link";
import classes from "./alerts.module.css";
import { ALERTS_EVERY, useAlerts } from "./api";
import { useAlertLine } from "./words";

const ASIDE_FOR = Object.keys(ASIDE_DAYS) as (keyof typeof ASIDE_DAYS)[];

/** One alert: what it says, whose, the way to what it is about, and the way to put it aside. */
const AlertLine = ({ alert, busy, onAside }: Readonly<{ alert: ControlAlert; busy: boolean; onAside: (days: number) => void }>) => {
  const { t } = useTranslation(NAMESPACES.controlRoom);
  const nameOf = useHostName();
  const format = useFormat();
  const line = useAlertLine()(alert);
  const warns = alert.level === ALERT_LEVELS.warning;
  const Mark = warns ? IconAlertTriangle : IconInfoCircle;
  return (
    <li className={classes.alert} data-testid="alert" data-kind={alert.kind} data-level={alert.level}>
      <Mark size={18} className={classes.mark} aria-hidden />
      <Stack gap={4} miw={0} style={{ flex: 1 }}>
        <VisuallyHidden>{t(`alerts.level.${alert.level}`)}</VisuallyHidden>
        <Text size="sm" fw={warns ? 600 : 400}>{line}</Text>
        {alert.agents.length > 0 && <Text size="xs" c="dimmed">{format.names(alert.agents.map(nameOf))}</Text>}
        <Anchor component={Link} to={alertPath(alert.kind)} size="sm" w="fit-content">{t(`alerts.show.${alert.kind}`)}</Anchor>
      </Stack>
      <Menu position="bottom-end" withinPortal>
        <Menu.Target>
          <ActionIcon variant="subtle" color="gray" loading={busy} aria-label={t("alerts.aside.of", { line })}>
            <IconEyeOff size={16} />
          </ActionIcon>
        </Menu.Target>
        <Menu.Dropdown maw={260}>
          <Menu.Label>{t("alerts.aside.title")}</Menu.Label>
          {ASIDE_FOR.map((time) => (
            <Menu.Item key={time} onClick={() => { onAside(ASIDE_DAYS[time]); }}>{t(`alerts.aside.${time}`)}</Menu.Item>
          ))}
          <Menu.Label>{t("alerts.aside.about")}</Menu.Label>
        </Menu.Dropdown>
      </Menu>
    </li>
  );
};

/** What needs the person, by the limits they set, the warnings first; one quiet line when nothing does. */
export const Alerts = () => {
  const { t } = useTranslation(NAMESPACES.controlRoom);
  const read = useAlerts(ALERTS_EVERY.page);
  const { call, busy, error } = useClick();
  const { data } = read;
  if (data === null) return null;
  return (
    <Section title={t("alerts.title")}>
      <AlertActions />
      <QueryState isPending={read.isPending} error={read.error} hasData={data !== undefined} onRetry={() => void read.refetch()}>
        {data !== undefined && (
          <Stack gap="sm" data-testid="alerts">
            {data.alerts.length === 0 ? (
              <Group gap="xs" wrap="nowrap" c="dimmed">
                <IconCheck size={18} aria-hidden style={{ flex: "none" }} />
                <Text size="sm">{t("alerts.none")}</Text>
              </Group>
            ) : (
              <ul className={classes.list}>
                {data.alerts.map((alert) => (
                  <AlertLine key={alert.kind} alert={alert} busy={busy === PUT_ASIDE_KEY} onAside={(days) => { call(PUT_ASIDE_KEY, { kind: alert.kind, days }); }} />
                ))}
              </ul>
            )}
            {error !== null && <StateView state={{ kind: "failed", message: error }} />}
            <Group justify="space-between" gap="xs">
              <Anchor component={Link} to={`${SETTINGS_PATH}?${new URLSearchParams({ [SETTINGS_GROUP_PARAM]: ALERTS_GROUP }).toString()}`} size="sm" c="dimmed">{t("alerts.limits")}</Anchor>
              {data.aside > 0 && (
                <Button variant="subtle" color="gray" size="compact-sm" loading={busy === BRING_BACK_KEY} onClick={() => { call(BRING_BACK_KEY, {}); }}>
                  {t("alerts.again")}
                </Button>
              )}
            </Group>
          </Stack>
        )}
      </QueryState>
    </Section>
  );
};

/** That only what an alert is about is shown or marked, with the way back to everything. */
export const OfAlert = ({ kind, how, onAll }: Readonly<{ kind: AlertKind; how: "only" | "marked"; onAll: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.controlRoom);
  return (
    <Group gap="sm" data-testid="of-alert">
      <Text size="sm">{t(`alerts.${how}`, { kind: t(`alerts.kinds.${kind}`) })}</Text>
      <Button variant="light" size="compact-sm" onClick={onAll}>{t(how === "only" ? "alerts.all" : "alerts.unmark")}</Button>
    </Group>
  );
};
