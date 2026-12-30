import type { AgentConnection, AgentInfo } from "@contracts/agents";
import { CONNECTION_IDS, CONNECTION_KINDS, HOOK_STATES, PLUGIN_COMPATIBLE_FROM, PLUGIN_STATES, SIGN_IN_STATES } from "@contracts/agents";
import { modelConnectionKey } from "@contracts/settings";
import { NAMESPACES } from "@core/constants";
import { DAY_MS } from "@core/time";
import { Anchor, Badge, Button, Group, Stack, Text } from "@mantine/core";
import { FixSteps, FIXES, hasSteps } from "@shared/agents/FixSteps";
import { Dialog } from "@shared/ui/Dialog";
import { DialogFooter } from "@shared/ui/DialogFooter";
import { SignInAgent } from "@shared/agents/SignInAgent";
import { TryAgent } from "@shared/agents/TryAgent";
import { accountOf, type AgentEntry, agentOn, connectionOf } from "@shared/agents/use-agents";
import { useClick } from "@shared/catalog/use-click";
import { UPDATE_ACTIONS, useUpdates } from "@shared/updates/use-updates";
import { useFormat } from "@shared/format";
import { PathText } from "@shared/ui/PathText";
import { QueryState } from "@shared/ui/QueryState";
import { StateView } from "@shared/ui/StateView";
import { useUnsaved } from "@shared/ui/use-unsaved";
import { type ReactNode, useState } from "react";
import { useTranslation } from "react-i18next";
import { type AgentsT, installedText, PluginState, Section, shiftsWaitOnCopy, useEntryName, useOldCopy } from "./parts";
import { ConnectionSection } from "./ConnectionSection";
import { TypedForms, useTypedForms } from "./typed-forms";

/** Whether this agent has Nightshift, whether that copy can run, and whether it is new enough. */
const pluginLine = (t: AgentsT, plugin: AgentInfo["plugin"], agent: string): string => {
  if (plugin.state === PLUGIN_STATES.skillsOnly) return t("plugin.skillsOnlyLine", { agent });
  if (plugin.state === PLUGIN_STATES.unusable) return t("plugin.unusableLine", { agent });
  if (plugin.state === PLUGIN_STATES.unknown) return t("plugin.unknownLine", { agent });
  if (!plugin.installed) return t("plugin.missingLine", { agent });
  const version = plugin.version ?? "";
  return plugin.compatible ? t("plugin.installedLine", { version }) : t("plugin.oldLine", { version, min: PLUGIN_COMPATIBLE_FROM });
};

const HOOK_COLORS: Readonly<Record<AgentInfo["plugin"]["hooks"], string>> = { [HOOK_STATES.on]: "teal", [HOOK_STATES.off]: "gray", [HOOK_STATES.unknown]: "yellow" };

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

/** Nightshift in the agent: which copy it has, what that copy needs, and whether its hooks run. */
const PluginSection = ({ agent, connection }: Readonly<{ agent: AgentInfo; connection: AgentConnection }>) => {
  const { t } = useTranslation(NAMESPACES.agents);
  const entryName = useEntryName();
  const name = connection.account === null ? agent.title : entryName(agent.host, connection.id, connection);
  const { call, busy, error } = useClick();
  const [asking, setAsking] = useState(false);
  const { plugin } = agentOn(agent, connection);
  const target = { host: agent.host, ...accountOf(connection) };
  const current = plugin.installed && plugin.compatible;
  // A copy that is there and too old is updated; anything less is installed.
  const byHand = plugin.installed || plugin.state === PLUGIN_STATES.unusable ? FIXES.update : FIXES.install;
  const updates = useUpdates().data;
  const old = useOldCopy(agent, connection);
  const behind = current ? old : undefined;

  const install = () => {
    setAsking(false);
    call("agent.plugin.install", target);
  };

  return (
    <Stack gap="xs" data-testid="agent-nightshift">
      <Group justify="space-between" wrap="nowrap" align="flex-start">
        <Text size="sm">
          {pluginLine(t, plugin, name)}
        </Text>
        <PluginState agent={agent} connection={connection} />
      </Group>
      {behind !== undefined && (
        <Group justify="space-between" wrap="nowrap">
          <Text size="sm">{t("updates.plugin.line", { ns: NAMESPACES.common, newest: updates?.plugin.newest, version: behind.version })}</Text>
          {behind.updatable ? (
            <Button size="xs" style={{ flex: "none" }} onClick={() => { call(UPDATE_ACTIONS.plugin, target); }} loading={busy !== null}>
              {t("plugin.update")}
            </Button>
          ) : (
            <Text size="sm" c="dimmed">{t("updates.plugin.manual", { ns: NAMESPACES.common, agent: name })}</Text>
          )}
        </Group>
      )}
      {behind !== undefined && !behind.updatable && <FixSteps fix={FIXES.update} host={agent.host} />}
      {plugin.verify !== null && <Text size="sm" c="dimmed" dir="ltr">{plugin.verify}</Text>}
      {!current && agent.installed && (plugin.installable ? (
        <Group>
          <Button size="xs" onClick={() => { setAsking(true); }} loading={busy !== null}>
            {plugin.installed ? t("plugin.update") : t("plugin.install")}
          </Button>
        </Group>
      ) : (
        <>
          <Text size="sm" c="dimmed">
            {t("plugin.manual", { agent: name })}
            {!hasSteps(byHand, agent.host) && (
              <>
                {" "}
                <Anchor href={agent.guideUrl} target="_blank" rel="noreferrer">
                  {t("steps.guide", { agent: name })}
                </Anchor>
              </>
            )}
          </Text>
          <FixSteps fix={byHand} host={agent.host} />
        </>
      ))}
      {/* The reason in the runtime's own words, for whoever helps with it. */}
      {plugin.detail !== null && <Text size="xs" c="dimmed" dir="ltr">{plugin.detail}</Text>}
      {(plugin.installed || plugin.hooks === HOOK_STATES.unknown) && (
        <Fact label={t("status.hooks")}>
          <Badge variant="light" color={HOOK_COLORS[plugin.hooks]} data-testid="agent-hooks">{t(`status.hooksState.${plugin.hooks}`)}</Badge>
        </Fact>
      )}
      {plugin.installed && plugin.hooks !== HOOK_STATES.on && <FixSteps fix={FIXES.hooks} host={agent.host} hint={plugin.hooksHint} prefix={connection.account?.terminalPrefix} />}
      {error !== null && <StateView state={{ kind: "failed", message: error }} />}
      <Dialog opened={asking} onClose={() => { setAsking(false); }} title={t("plugin.confirmTitle", { agent: name })} centered>
        <Stack gap="md">
          <Text size="sm">{t("plugin.confirmBody", { agent: name })}</Text>
          <DialogFooter>
            <Button variant="default" onClick={() => { setAsking(false); }}>
              {t("actions.cancel", { ns: NAMESPACES.common })}
            </Button>
            <Button onClick={install}>{t("plugin.confirm")}</Button>
          </DialogFooter>
        </Stack>
      </Dialog>
    </Stack>
  );
};

/** How long before a sign-in ends the page asks for a new one: a shift may run unattended for days. */
const ENDS_SOON_DAYS = 5;

const endsSoon = (until: string): boolean => Date.parse(until) - Date.now() < ENDS_SOON_DAYS * DAY_MS;

/** The agent's command line and the connection's sign-in or key: is it there, and can it be given work. */
const StatusSection = ({ agent, connection }: Readonly<{ agent: AgentInfo; connection: AgentConnection }>) => {
  const { t } = useTranslation(NAMESPACES.agents);
  const format = useFormat();
  const { signedIn, signedInUntil } = agentOn(agent, connection);
  const until = connection.kind === CONNECTION_KINDS.signIn && signedIn === SIGN_IN_STATES.yes ? signedInUntil : null;
  return (
    <Stack gap={6} data-testid="agent-status">
      <Fact label={t("status.cli")}>
        <Text size="sm">{installedText(t, agent)}</Text>
        {agent.path !== null && <PathText path={agent.path} size="xs" c="dimmed" />}
      </Fact>
      {until !== null && (
        <Fact label={t("status.signedInUntil")}>
          <Text size="sm" {...(endsSoon(until) ? { c: "orange" } : {})} data-testid="sign-in-until">{format.dateTime(until)}</Text>
        </Fact>
      )}
      {agent.installed && <TryAgent agent={agent} connection={connection} />}
      {until !== null && endsSoon(until) && (
        <>
          <Text size="sm">{t("status.endsSoon")}</Text>
          <SignInAgent agent={agent} connection={connection} />
        </>
      )}
    </Stack>
  );
};

const OFFERS = ["chat", "shift", "schedule"] as const;

/** What the agent can do, each on its own; what it cannot do says why, and the rest still works. */
const OffersSection = ({ agent, connection }: Readonly<{ agent: AgentInfo; connection: AgentConnection }>) => {
  const { t } = useTranslation(NAMESPACES.agents);
  return (
    <Stack gap={6} data-testid="agent-offers">
      {OFFERS.map((offer) => {
        const offered = agent.capabilities[offer];
        // An agent that can work a shift does so with its own Nightshift copy; until that copy can run, it cannot.
        const waiting = offered && offer === "shift" && shiftsWaitOnCopy(agentOn(agent, connection));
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

/** What the page asks of the window as it opens. */
interface Asked {
  readonly keychainAvailable: boolean;
  /** The connection's form is asked for. */
  readonly isEditAsked: boolean;
  /** The form asked for is open. */
  readonly onEditOpen: () => void;
  readonly onRemoved: () => void;
}

/** The way to an agent that is not on the computer, and a second look for it once the person has followed it. */
export const InstallSteps = ({ agent, looking, onLook }: Readonly<{ agent: AgentInfo; /** The agent is being asked how it stands. */ looking: boolean; onLook: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.agents);
  return (
    <Section title={t("steps.title")}>
      <Text size="sm">{t("steps.install", { agent: agent.title })}</Text>
      <Group gap="md">
        <Anchor href={agent.guideUrl} target="_blank" rel="noreferrer" size="sm">
          {t("steps.guide", { agent: agent.title })}
        </Anchor>
        <Button size="compact-xs" variant="light" loading={looking} onClick={onLook}>
          {t("try.again")}
        </Button>
      </Group>
    </Section>
  );
};

interface DetailsProps extends Asked {
  readonly agent: AgentInfo;
  readonly connection: AgentConnection;
  readonly looking: boolean;
  readonly onLook: () => void;
}

const AgentDetails = ({ agent, connection, looking, onLook, ...asked }: Readonly<DetailsProps>) => {
  const { t } = useTranslation(NAMESPACES.agents);
  return (
    <Stack gap="lg">
      {!agent.installed && <InstallSteps agent={agent} looking={looking} onLook={onLook} />}
      <Section title={t("status.title")}>
        <StatusSection agent={agent} connection={connection} />
      </Section>
      <Section title={t("columns.plugin")}>
        <PluginSection agent={agent} connection={connection} />
      </Section>
      <Section title={t("offers.title")}>
        <OffersSection agent={agent} connection={connection} />
      </Section>
      <Section title={t("connections.title")}>
        <ConnectionSection agent={agent} connection={connection} {...asked} />
      </Section>
    </Stack>
  );
};

/** The entry a window is about: an agent and one of its connections, or null for the one it runs on by default. */
export interface Opened {
  readonly entry: AgentEntry;
  readonly connection: string | null;
}

/**
 * One connection of an agent: what it needs next, Nightshift in the agent, what the agent can do, then
 * the connection's name, key and models. It asks before it closes over a form that holds something unsaved.
 */
export const AgentDialog = ({ opened, onClose, ...asked }: Readonly<{ opened: Opened | null; onClose: () => void } & Asked>) => {
  const { t } = useTranslation(NAMESPACES.agents);
  const nameOf = useEntryName();
  const { setTyped, close, question } = useUnsaved(onClose);
  const tell = useTypedForms(setTyped);
  if (opened === null) return <Dialog opened={false} onClose={onClose} />;
  const { host, query } = opened.entry;
  const agent = query.data;
  const connection = agent === undefined ? undefined : connectionOf(agent, opened.connection);
  return (
    <>
      <Dialog opened onClose={close} size="lg" title={nameOf(host, connection?.id ?? opened.connection ?? CONNECTION_IDS.signIn, connection)}>
        <TypedForms.Provider value={tell}>
          <QueryState isPending={query.isPending} error={query.error} hasData={agent !== undefined} onRetry={() => void query.refetch()}>
            {agent !== undefined && connection === undefined && <StateView state={{ kind: "empty", message: t("refused.unknown-connection") }} />}
            {agent !== undefined && connection !== undefined && <AgentDetails key={modelConnectionKey(host, connection.id)} agent={agent} connection={connection} looking={query.isFetching} onLook={() => void query.refetch()} {...asked} />}
          </QueryState>
        </TypedForms.Provider>
      </Dialog>
      {question}
    </>
  );
};
