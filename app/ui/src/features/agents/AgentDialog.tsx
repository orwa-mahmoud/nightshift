import type { AgentInfo } from "@contracts/agents";
import { HOOK_STATES, PLUGIN_COMPATIBLE_FROM, PLUGIN_STATES, SIGN_IN_STATES } from "@contracts/agents";
import { NAMESPACES } from "@core/constants";
import { DAY_MS } from "@core/time";
import { Anchor, Badge, Button, Group, Stack, Text } from "@mantine/core";
import { FixSteps, FIXES, hasSteps } from "@shared/agents/FixSteps";
import { Dialog } from "@shared/ui/Dialog";
import { SignInAgent } from "@shared/agents/SignInAgent";
import { TryAgent } from "@shared/agents/TryAgent";
import { type AgentEntry, useAgentTitle } from "@shared/agents/use-agents";
import { useClick } from "@shared/catalog/use-click";
import { UPDATE_ACTIONS, useUpdates } from "@shared/updates/use-updates";
import { useFormat } from "@shared/format";
import { PathText } from "@shared/ui/PathText";
import { QueryState } from "@shared/ui/QueryState";
import { StateView } from "@shared/ui/StateView";
import { useUnsaved } from "@shared/ui/use-unsaved";
import { type ReactNode, useState } from "react";
import { useTranslation } from "react-i18next";
import { type AgentsT, installedText, PluginState, Section, shiftsWaitOnCopy } from "./parts";
import { ConnectionsSection } from "./ConnectionsSection";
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
const PluginSection = ({ agent }: Readonly<{ agent: AgentInfo }>) => {
  const { t } = useTranslation(NAMESPACES.agents);
  const name = agent.title;
  const { call, busy, error } = useClick();
  const [asking, setAsking] = useState(false);
  const plugin = agent.plugin;
  const current = plugin.installed && plugin.compatible;
  // A copy that is there and too old is updated; anything less is installed.
  const byHand = plugin.installed || plugin.state === PLUGIN_STATES.unusable ? FIXES.update : FIXES.install;
  const updates = useUpdates().data;
  const behind = current ? updates?.plugin.old.find((copy) => copy.host === agent.host) : undefined;

  const install = () => {
    setAsking(false);
    call("agent.plugin.install", { host: agent.host });
  };

  return (
    <Stack gap="xs" data-testid="agent-nightshift">
      <Group justify="space-between" wrap="nowrap" align="flex-start">
        <Text size="sm">
          {pluginLine(t, plugin, name)}
        </Text>
        <PluginState agent={agent} />
      </Group>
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
      {plugin.installed && plugin.hooks !== HOOK_STATES.on && <FixSteps fix={FIXES.hooks} host={agent.host} hint={plugin.hooksHint} />}
      {error !== null && <StateView state={{ kind: "failed", message: error }} />}
      <Dialog opened={asking} onClose={() => { setAsking(false); }} title={t("plugin.confirmTitle", { agent: name })} centered>
        <Stack gap="md">
          <Text size="sm">{t("plugin.confirmBody", { agent: name })}</Text>
          <Group justify="flex-end">
            <Button variant="default" onClick={() => { setAsking(false); }}>
              {t("actions.cancel", { ns: NAMESPACES.common })}
            </Button>
            <Button onClick={install}>{t("plugin.confirm")}</Button>
          </Group>
        </Stack>
      </Dialog>
    </Stack>
  );
};

/** How long before a sign-in ends the page asks for a new one: a shift may run unattended for days. */
const ENDS_SOON_DAYS = 5;

const endsSoon = (until: string): boolean => Date.parse(until) - Date.now() < ENDS_SOON_DAYS * DAY_MS;

/** The agent's command line and its sign-in: is it there, and can it be given work. */
const StatusSection = ({ agent }: Readonly<{ agent: AgentInfo }>) => {
  const { t } = useTranslation(NAMESPACES.agents);
  const format = useFormat();
  const until = agent.signedIn === SIGN_IN_STATES.yes ? agent.signedInUntil : null;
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
      {agent.installed && <TryAgent agent={agent} />}
      {until !== null && endsSoon(until) && (
        <>
          <Text size="sm">{t("status.endsSoon")}</Text>
          <SignInAgent agent={agent} />
        </>
      )}
    </Stack>
  );
};

const OFFERS = ["chat", "shift", "schedule"] as const;

/** What the agent can do, each on its own; what it cannot do says why, and the rest still works. */
const OffersSection = ({ agent }: Readonly<{ agent: AgentInfo }>) => {
  const { t } = useTranslation(NAMESPACES.agents);
  return (
    <Stack gap={6} data-testid="agent-offers">
      {OFFERS.map((offer) => {
        const offered = agent.capabilities[offer];
        // An agent that can work a shift does so with its own Nightshift copy; until that copy can run, it cannot.
        const waiting = offered && offer === "shift" && shiftsWaitOnCopy(agent);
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

/** What the page asks of the dialog as it opens: the key's field, or the form of a connection, empty for a new one. */
interface Asked {
  readonly keychainAvailable: boolean;
  readonly focusKey: boolean;
  readonly askedConnection: string | null;
  /** The form asked for is open. */
  readonly onConnectionOpen: () => void;
}

const AgentDetails = ({ agent, looking, onLook, ...asked }: Readonly<{ agent: AgentInfo; /** The agent is being asked how it stands. */ looking: boolean; onLook: () => void } & Asked>) => {
  const { t } = useTranslation(NAMESPACES.agents);
  const name = agent.title;
  return (
    <Stack gap="lg">
      {!agent.installed && (
        <Section title={t("steps.title")}>
          <Text size="sm">{t("steps.install", { agent: name })}</Text>
          <Group gap="md">
            <Anchor href={agent.guideUrl} target="_blank" rel="noreferrer" size="sm">
              {t("steps.guide", { agent: name })}
            </Anchor>
            <Button size="compact-xs" variant="light" loading={looking} onClick={onLook}>
              {t("try.again")}
            </Button>
          </Group>
        </Section>
      )}
      <Section title={t("status.title")}>
        <StatusSection agent={agent} />
      </Section>
      <Section title={t("columns.plugin")}>
        <PluginSection agent={agent} />
      </Section>
      <Section title={t("offers.title")}>
        <OffersSection agent={agent} />
      </Section>
      <Section title={t("connections.title")}>
        <ConnectionsSection agent={agent} {...asked} />
      </Section>
    </Stack>
  );
};

/**
 * One agent: what it needs next, Nightshift in it, what it can do, then its connections with their
 * keys and models. It asks before it closes over a form that holds something unsaved.
 */
export const AgentDialog = ({ entry, onClose, ...asked }: Readonly<{ entry: AgentEntry | null; onClose: () => void } & Asked>) => {
  const title = useAgentTitle();
  const { setTyped, close, question } = useUnsaved(onClose);
  const tell = useTypedForms(setTyped);
  if (entry === null) return <Dialog opened={false} onClose={onClose} />;
  const { query } = entry;
  return (
    <>
      <Dialog opened onClose={close} size="lg" title={title(entry.host)}>
        <TypedForms.Provider value={tell}>
          <QueryState isPending={query.isPending} error={query.error} hasData={query.data !== undefined} onRetry={() => void query.refetch()}>
            {query.data !== undefined && <AgentDetails key={entry.host} agent={query.data} looking={query.isFetching} onLook={() => void query.refetch()} {...asked} />}
          </QueryState>
        </TypedForms.Provider>
      </Dialog>
      {question}
    </>
  );
};
