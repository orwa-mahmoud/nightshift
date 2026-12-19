import type { AgentInfo } from "@contracts/agents";
import { CONNECTIONS, HOOK_STATES, PLUGIN_COMPATIBLE_FROM, PLUGIN_STATES, SIGN_IN_STATES } from "@contracts/agents";
import { NAMESPACES } from "@core/constants";
import { Anchor, Badge, Button, Code, Group, Modal, Stack, Text } from "@mantine/core";
import { TryAgent } from "@shared/agents/TryAgent";
import { type AgentEntry, useAgentTitle } from "@shared/agents/use-agents";
import { useClick } from "@shared/catalog/use-click";
import { UPDATE_ACTIONS, useUpdates } from "@shared/updates/use-updates";
import { useOwnEscape } from "@shared/hooks/use-own-escape";
import { QueryState } from "@shared/ui/QueryState";
import { StateView } from "@shared/ui/StateView";
import { type ReactNode, useState } from "react";
import { useTranslation } from "react-i18next";
import { type AgentsT, installedText, PluginState, Section, shiftsWaitOnCopy } from "./parts";
import { ConnectionsSection } from "./ConnectionsSection";

/** Whether this agent has Nightshift, whether that copy can run, and whether it is new enough. */
const pluginLine = (t: AgentsT, plugin: AgentInfo["plugin"], agent: string): string => {
  if (plugin.state === PLUGIN_STATES.skillsOnly) return t("plugin.skillsOnlyLine", { agent });
  if (plugin.state === PLUGIN_STATES.unusable) return t("plugin.unusableLine", { agent });
  if (plugin.state === PLUGIN_STATES.unknown) return t("plugin.unknownLine", { agent });
  if (!plugin.installed) return t("plugin.missingLine", { agent });
  const version = plugin.version ?? "";
  return plugin.compatible ? t("plugin.installedLine", { version }) : t("plugin.oldLine", { version, min: PLUGIN_COMPATIBLE_FROM });
};

const PluginSection = ({ agent }: Readonly<{ agent: AgentInfo }>) => {
  const { t } = useTranslation(NAMESPACES.agents);
  const name = agent.title;
  const { call, busy, error } = useClick();
  const [asking, setAsking] = useState(false);
  const plugin = agent.plugin;
  const current = plugin.installed && plugin.compatible;
  const updates = useUpdates().data;
  const behind = current ? updates?.plugin.old.find((copy) => copy.host === agent.host) : undefined;

  const install = () => {
    setAsking(false);
    call("agent.plugin.install", { host: agent.host });
  };

  return (
    <Stack gap="xs">
      <Text size="sm">
        {pluginLine(t, plugin, name)}
      </Text>
      {behind !== undefined && (
        <Group justify="space-between" wrap="nowrap">
          <Text size="sm">{t("updates.plugin.line", { ns: NAMESPACES.common, newest: updates?.plugin.newest, version: behind.version })}</Text>
          {behind.updatable ? (
            <Button size="xs" style={{ flex: "none" }} onClick={() => { call(UPDATE_ACTIONS.plugin, { host: agent.host }); }} loading={busy !== null}>
              {t("plugin.update")}
            </Button>
          ) : (
            <Text size="sm" c="dimmed">{t("updates.plugin.manual", { ns: NAMESPACES.common, agent: name })}</Text>
          )}
        </Group>
      )}
      {plugin.detail !== null && <Text size="sm" c="dimmed" dir="ltr">{plugin.detail}</Text>}
      {plugin.verify !== null && <Text size="sm" c="dimmed">{plugin.verify}</Text>}
      {!current && agent.installed && (plugin.installable ? (
        <Group>
          <Button size="xs" onClick={() => { setAsking(true); }} loading={busy !== null}>
            {plugin.installed ? t("plugin.update") : t("plugin.install")}
          </Button>
        </Group>
      ) : (
        <Text size="sm" c="dimmed">
          {t("plugin.manual", { agent: name })}{" "}
          <Anchor href={agent.guideUrl} target="_blank" rel="noreferrer">
            {t("steps.guide", { agent: name })}
          </Anchor>
        </Text>
      ))}
      {error !== null && <StateView state={{ kind: "failed", message: error }} />}
      <Modal opened={asking} onClose={() => { setAsking(false); }} title={t("plugin.confirmTitle", { agent: name })} centered>
        <Stack gap="md">
          <Text size="sm">{t("plugin.confirmBody", { agent: name })}</Text>
          <Group justify="flex-end">
            <Button variant="default" onClick={() => { setAsking(false); }}>
              {t("actions.cancel", { ns: NAMESPACES.common })}
            </Button>
            <Button onClick={install}>{t("plugin.confirm")}</Button>
          </Group>
        </Stack>
      </Modal>
    </Stack>
  );
};

const HOOK_COLORS: Readonly<Record<AgentInfo["plugin"]["hooks"], string>> = { [HOOK_STATES.on]: "teal", [HOOK_STATES.off]: "gray", [HOOK_STATES.unknown]: "yellow" };
const SIGN_IN_COLORS: Readonly<Record<AgentInfo["signedIn"], string>> = { [SIGN_IN_STATES.yes]: "teal", [SIGN_IN_STATES.no]: "orange", [SIGN_IN_STATES.unknown]: "yellow" };

const Fact = ({ label, children }: Readonly<{ label: string; children: ReactNode }>) => (
  <Group justify="space-between" wrap="nowrap" gap="md" align="flex-start">
    <Text size="sm" c="dimmed">
      {label}
    </Text>
    <Group gap={6} justify="flex-end" style={{ minWidth: 0 }}>
      {children}
    </Group>
  </Group>
);

/** The command line, the sign-in, Nightshift in the agent and its hooks: four facts, each found on its own. */
const StatusSection = ({ agent }: Readonly<{ agent: AgentInfo }>) => {
  const { t } = useTranslation(NAMESPACES.agents);
  return (
    <Stack gap={6} data-testid="agent-status">
      <Fact label={t("status.cli")}>
        <Text size="sm">{installedText(t, agent)}</Text>
        {agent.path !== null && <Text size="xs" c="dimmed" dir="ltr" truncate>{agent.path}</Text>}
      </Fact>
      {agent.installed && (
        <Fact label={t("status.signIn")}>
          <Badge variant="light" color={SIGN_IN_COLORS[agent.signedIn]} data-testid="agent-sign-in">{t(`status.signedIn.${agent.signedIn}`)}</Badge>
        </Fact>
      )}
      {agent.installed && <TryAgent agent={agent} />}
      <Fact label={t("status.runtime")}>
        <PluginState agent={agent} />
      </Fact>
      <Fact label={t("status.hooks")}>
        <Badge variant="light" color={HOOK_COLORS[agent.plugin.hooks]} data-testid="agent-hooks">{t(`status.hooksState.${agent.plugin.hooks}`)}</Badge>
      </Fact>
      {agent.plugin.installed && agent.plugin.hooks !== HOOK_STATES.on && agent.plugin.hooksHint !== null && <Text size="xs" c="dimmed">{agent.plugin.hooksHint}</Text>}
    </Stack>
  );
};

const OFFERS = ["chat", "worker", "schedule"] as const;

/** What the agent can do, each on its own; what it cannot do says why, and the rest still works. */
const OffersSection = ({ agent }: Readonly<{ agent: AgentInfo }>) => {
  const { t } = useTranslation(NAMESPACES.agents);
  return (
    <Stack gap={6} data-testid="agent-offers">
      {OFFERS.map((offer) => {
        const offered = agent.capabilities[offer];
        // An agent that can work a shift does so with its own Nightshift copy; until that copy can run, it cannot.
        const waiting = offered && offer === "worker" && shiftsWaitOnCopy(agent);
        return (
          <Stack key={offer} gap={2}>
            <Fact label={t(`offers.${offer}`)}>
              {waiting ? (
                <Badge variant="light" color="orange">{t("offers.needsNightshift")}</Badge>
              ) : (
                <Badge variant="light" color={offered ? "teal" : "gray"}>{offered ? t("offers.yes") : t("offers.no")}</Badge>
              )}
            </Fact>
            {!offered && <Text size="xs" c="dimmed">{t(`offers.why.${offer}`, { agent: agent.title })}</Text>}
            {waiting && <Text size="xs" c="dimmed">{t("offers.why.needsNightshift", { agent: agent.title })}</Text>}
          </Stack>
        );
      })}
    </Stack>
  );
};

const AgentDetails = ({ agent, keychainAvailable, focusKey }: Readonly<{ agent: AgentInfo; keychainAvailable: boolean; focusKey: boolean }>) => {
  const { t } = useTranslation(NAMESPACES.agents);
  const name = agent.title;
  const needsSignIn = agent.installed && agent.signedIn === SIGN_IN_STATES.no && agent.connection === CONNECTIONS.none;
  return (
    <Stack gap="lg">
      {(!agent.installed || needsSignIn) && (
        <Section title={t("steps.title")}>
          <Text size="sm">{agent.installed ? t("steps.signIn", { agent: name }) : t("steps.install", { agent: name })}</Text>
          {needsSignIn && agent.signInCommand !== null && <Code block dir="ltr">{agent.signInCommand}</Code>}
          <Anchor href={agent.guideUrl} target="_blank" rel="noreferrer" size="sm">
            {t("steps.guide", { agent: name })}
          </Anchor>
        </Section>
      )}
      <Section title={t("status.title")}>
        <StatusSection agent={agent} />
      </Section>
      <Section title={t("offers.title")}>
        <OffersSection agent={agent} />
      </Section>
      <Section title={t("connections.title")}>
        <ConnectionsSection agent={agent} keychainAvailable={keychainAvailable} focusKey={focusKey} />
      </Section>
      <Section title={t("columns.plugin")}>
        <PluginSection agent={agent} />
      </Section>
    </Stack>
  );
};

/** One agent: what it needs next, its key, the Nightshift plugin in it, and its models. */
export const AgentDialog = ({ entry, keychainAvailable, focusKey, onClose }: Readonly<{ entry: AgentEntry | null; keychainAvailable: boolean; focusKey: boolean; onClose: () => void }>) => {
  const title = useAgentTitle();
  const escape = useOwnEscape(entry !== null, onClose);
  if (entry === null) return <Modal opened={false} onClose={onClose} {...escape} />;
  const { query } = entry;
  return (
    <Modal opened onClose={onClose} size="lg" title={title(entry.host)} {...escape}>
      <QueryState isPending={query.isPending} error={query.error} hasData={query.data !== undefined} onRetry={() => void query.refetch()}>
        {query.data !== undefined && <AgentDetails key={entry.host} agent={query.data} keychainAvailable={keychainAvailable} focusKey={focusKey} />}
      </QueryState>
    </Modal>
  );
};
