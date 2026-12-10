import type { AgentInfo } from "@contracts/agents";
import { CONNECTIONS, PLUGIN_COMPATIBLE_FROM, SIGN_IN_STATES } from "@contracts/agents";
import { ACTION_KINDS } from "@contracts/catalog";
import type { ChatHost } from "@contracts/chat";
import { NAMESPACES, QUERY_KEYS } from "@core/constants";
import { Anchor, Badge, Button, Drawer, Group, Modal, PasswordInput, ScrollArea, Skeleton, Stack, Text, Title } from "@mantine/core";
import { type AgentEntry, useAgents } from "@shared/agents/use-agents";
import { ApiError } from "@shared/api/client";
import { clickCall, useAction, useCatalog } from "@shared/catalog/context";
import { CatalogTable } from "@shared/table/CatalogTable";
import { QueryState } from "@shared/ui/QueryState";
import { StateView } from "@shared/ui/StateView";
import { useQueryClient } from "@tanstack/react-query";
import { type ReactNode, useCallback, useMemo, useState } from "react";
import { PageHeading } from "@shared/ui/PageActions";
import { IconRobot } from "@tabler/icons-react";
import type { ColumnInput } from "@adapttable/mantine";
import type { TFunction } from "i18next";
import { useTranslation } from "react-i18next";
import { installPlugin, removeKey, saveKey } from "./api";
import { useReceiptProblem } from "@shared/catalog/receipt-problem";

const CONNECTION_COLORS: Readonly<Record<AgentInfo["connection"], string>> = {
  [CONNECTIONS.subscription]: "teal",
  [CONNECTIONS.apiKey]: "blue",
  [CONNECTIONS.none]: "gray",
};

/** The agent's CLI did not say whether it is signed in, and no key is saved: the app cannot tell how it connects. */
const connectionUnknown = (agent: AgentInfo) => agent.connection === CONNECTIONS.none && agent.signedIn === SIGN_IN_STATES.unknown;

type AgentsT = TFunction<typeof NAMESPACES.agents>;

/** Whether this agent has Nightshift, and whether it is new enough. */
const pluginLine = (t: AgentsT, plugin: AgentInfo["plugin"], agent: string): string => {
  if (!plugin.installed) return t("plugin.missingLine", { agent });
  const version = plugin.version ?? "";
  return plugin.compatible ? t("plugin.installedLine", { version }) : t("plugin.oldLine", { version, min: PLUGIN_COMPATIBLE_FROM });
};

const installedText = (t: AgentsT, agent: AgentInfo): string => {
  if (!agent.installed) return t("installed.no");
  return agent.version === null ? t("installed.noVersion") : t("installed.version", { version: agent.version });
};

/** Turns a failed call into words for the part of the screen that made it. */
const useFailure = () => {
  const { t } = useTranslation();
  return (cause: unknown) => (cause instanceof ApiError ? t(`errors.${cause.code}`) : String(cause));
};

/** Keeps an agent's row current from an answer that already carries it. */
const useStoreAgent = () => {
  const queryClient = useQueryClient();
  return (agent: AgentInfo) => queryClient.setQueryData(QUERY_KEYS.agent(agent.host), agent);
};

const Section = ({ title, children }: Readonly<{ title: string; children: ReactNode }>) => (
  <Stack gap={6}>
    <Title order={3} size="h5">
      {title}
    </Title>
    {children}
  </Stack>
);

const PluginState = ({ agent }: Readonly<{ agent: AgentInfo }>) => {
  const { t } = useTranslation(NAMESPACES.agents);
  if (!agent.plugin.installed) return <Badge variant="light" color="gray">{t("plugin.missing")}</Badge>;
  if (!agent.plugin.compatible) return <Badge variant="light" color="orange">{t("plugin.old", { min: PLUGIN_COMPATIBLE_FROM })}</Badge>;
  return (
    <Badge variant="light" color="teal">
      {agent.plugin.version === null ? t("plugin.currentNoVersion") : t("plugin.current", { version: agent.plugin.version })}
    </Badge>
  );
};

const KeySection = ({ agent, keychainAvailable, focusKey }: Readonly<{ agent: AgentInfo; keychainAvailable: boolean; focusKey: boolean }>) => {
  const { t } = useTranslation(NAMESPACES.agents);
  const name = t(`hosts.${agent.host}`);
  const catalog = useCatalog();
  const problemOf = useReceiptProblem();
  const failure = useFailure();
  const store = useStoreAgent();
  const [key, setKey] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  if (!agent.takesApiKey) return <Text size="sm" c="dimmed">{t("key.notTaken", { agent: name })}</Text>;
  if (!keychainAvailable) return <Text size="sm" c="dimmed">{t("key.noKeychain")}</Text>;

  const save = () => {
    setError(null);
    setBusy(true);
    saveKey(agent.host, key.trim())
      .then(
        (saved) => {
          setKey("");
          store(saved);
        },
        (cause: unknown) => { setError(failure(cause)); },
      )
      .finally(() => { setBusy(false); });
  };
  const remove = () => {
    setError(null);
    catalog.execute(clickCall("agent.key.remove", { host: agent.host })).then(
      (receipt) => {
        if (receipt.status !== "executed") setError(problemOf(receipt));
      },
      (cause: unknown) => { setError(failure(cause)); },
    );
  };

  return (
    <Stack gap="xs">
      {agent.connection === CONNECTIONS.apiKey ? (
        <Group justify="space-between" align="center">
          <Text size="sm">{t("key.saved", { agent: name })}</Text>
          <Button size="xs" color="red" variant="light" onClick={remove}>
            {t("key.remove")}
          </Button>
        </Group>
      ) : (
        <Group align="flex-end" gap="xs">
          <PasswordInput
            style={{ flex: 1 }}
            label={t("key.label", { agent: name })}
            description={t("key.hint", { agent: name })}
            value={key}
            onChange={(event) => { setKey(event.currentTarget.value); }}
            autoComplete="off"
            data-autofocus={focusKey ? true : undefined}
            dir="ltr"
          />
          <Button size="sm" onClick={save} loading={busy} disabled={key.trim() === ""}>
            {t("key.save")}
          </Button>
        </Group>
      )}
      {error !== null && <StateView state={{ kind: "failed", message: error }} />}
    </Stack>
  );
};

const PluginSection = ({ agent }: Readonly<{ agent: AgentInfo }>) => {
  const { t } = useTranslation(NAMESPACES.agents);
  const name = t(`hosts.${agent.host}`);
  const catalog = useCatalog();
  const problemOf = useReceiptProblem();
  const failure = useFailure();
  const [asking, setAsking] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const plugin = agent.plugin;
  const current = plugin.installed && plugin.compatible;

  const install = () => {
    setAsking(false);
    setError(null);
    setBusy(true);
    catalog
      .execute(clickCall("agent.plugin.install", { host: agent.host }))
      .then(
        (receipt) => {
          if (receipt.status !== "executed") setError(problemOf(receipt));
        },
        (cause: unknown) => { setError(failure(cause)); },
      )
      .finally(() => { setBusy(false); });
  };

  return (
    <Stack gap="xs">
      <Text size="sm">
        {pluginLine(t, plugin, name)}
      </Text>
      {!current && agent.installed && (plugin.installable ? (
        <Group>
          <Button size="xs" onClick={() => { setAsking(true); }} loading={busy}>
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

const AgentDetails = ({ agent, keychainAvailable, focusKey }: Readonly<{ agent: AgentInfo; keychainAvailable: boolean; focusKey: boolean }>) => {
  const { t } = useTranslation(NAMESPACES.agents);
  const name = t(`hosts.${agent.host}`);
  const needsSignIn = agent.installed && agent.signedIn === SIGN_IN_STATES.no && agent.connection === CONNECTIONS.none;
  return (
    <Stack gap="lg">
      {(!agent.installed || needsSignIn) && (
        <Section title={t("steps.title")}>
          <Text size="sm">{agent.installed ? t("steps.signIn", { agent: name }) : t("steps.install", { agent: name })}</Text>
          <Anchor href={agent.guideUrl} target="_blank" rel="noreferrer" size="sm">
            {t("steps.guide", { agent: name })}
          </Anchor>
        </Section>
      )}
      {agent.installed && (
        <Section title={t("key.title")}>
          <KeySection agent={agent} keychainAvailable={keychainAvailable} focusKey={focusKey} />
        </Section>
      )}
      <Section title={t("columns.plugin")}>
        <PluginSection agent={agent} />
      </Section>
      {agent.installed && (
        <Section title={t("models.title")}>
          {agent.models.length === 0 ? (
            <Text size="sm" c="dimmed">
              {t("models.none")}
            </Text>
          ) : (
            <ScrollArea.Autosize mah={200}>
              <Group gap={4}>
                {agent.models.map((model) => (
                  <Badge key={model} variant="default" tt="none" dir="ltr">
                    {model}
                  </Badge>
                ))}
              </Group>
            </ScrollArea.Autosize>
          )}
        </Section>
      )}
    </Stack>
  );
};

/** One agent: what it needs next, its key, the Nightshift plugin in it, and its models. */
const AgentDrawer = ({ entry, keychainAvailable, focusKey, onClose }: Readonly<{ entry: AgentEntry | null; keychainAvailable: boolean; focusKey: boolean; onClose: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.agents);
  if (entry === null) return <Drawer opened={false} onClose={onClose} />;
  const { query } = entry;
  return (
    <Drawer opened onClose={onClose} position="right" size="lg" title={t(`hosts.${entry.host}`)}>
      <QueryState isPending={query.isPending} error={query.error} hasData={query.data !== undefined} onRetry={() => void query.refetch()}>
        {query.data !== undefined && <AgentDetails agent={query.data} keychainAvailable={keychainAvailable} focusKey={focusKey} />}
      </QueryState>
    </Drawer>
  );
};

/** A cell of an agent's row: its own loading mark until that agent answers, and nothing once it failed. */
const AgentCell = ({ entry, children }: Readonly<{ entry: AgentEntry; children: (agent: AgentInfo) => ReactNode }>) => {
  const { t } = useTranslation();
  if (entry.query.data !== undefined) return <>{children(entry.query.data)}</>;
  if (entry.query.isPending) return <Skeleton height={14} width={80} radius="sm" aria-label={t("states.loading")} data-testid="agent-loading" />;
  return null;
};

/** The failed agent's reason, in the row's first data column; the drawer offers a retry. */
const AgentFailure = ({ entry }: Readonly<{ entry: AgentEntry }>) => {
  const failure = useFailure();
  return (
    <Text size="sm" c="red" data-testid="agent-failed">
      {failure(entry.query.error)}
    </Text>
  );
};

/** How many models the agent lists; an installed agent that lists none uses its own default. */
const modelsText = (t: AgentsT, agent: AgentInfo): string =>
  agent.models.length === 0 && agent.installed ? t("models.ownDefault") : t("models.count", { count: agent.models.length });

/** One agent's card: its name and Nightshift in it, whether it is installed, how it is connected and its models. */
const AgentCard = ({ entry }: Readonly<{ entry: AgentEntry }>) => {
  const { t } = useTranslation(NAMESPACES.agents);
  return (
    <Stack gap="xs" style={{ cursor: "pointer" }} data-testid="agent-card">
      <Group justify="space-between" wrap="nowrap">
        <Group gap={8} wrap="nowrap">
          <IconRobot size={18} color="var(--mantine-primary-color-filled)" />
          <Text fw={600}>{t(`hosts.${entry.host}`)}</Text>
        </Group>
        <AgentCell entry={entry}>{(agent) => <PluginState agent={agent} />}</AgentCell>
      </Group>
      {entry.query.isError ? (
        <AgentFailure entry={entry} />
      ) : (
        <Text size="sm" c="dimmed">
          <AgentCell entry={entry}>{(agent) => installedText(t, agent)}</AgentCell>
        </Text>
      )}
      <Group justify="space-between">
        <AgentCell entry={entry}>
          {(agent) => (
            <Badge variant="light" color={CONNECTION_COLORS[agent.connection]} data-testid="agent-connection">
              {connectionUnknown(agent) ? t("connection.unknown") : t(`connection.${agent.connection}`)}
            </Badge>
          )}
        </AgentCell>
        <Text size="xs" c="dimmed">
          <AgentCell entry={entry}>{(agent) => modelsText(t, agent)}</AgentCell>
        </Text>
      </Group>
    </Stack>
  );
};

/** The agents table's columns; each cell waits for its own agent's answer. */
const agentColumns = (t: AgentsT): ColumnInput<AgentEntry>[] => [
  { key: "host", header: t("columns.agent"), sortable: true, accessor: (entry) => t(`hosts.${entry.host}`) },
  {
    key: "version",
    header: t("columns.installed"),
    accessor: (entry) =>
      entry.query.isError ? (
        <AgentFailure entry={entry} />
      ) : (
        <AgentCell entry={entry}>
          {(agent) => installedText(t, agent)}
        </AgentCell>
      ),
  },
  {
    key: "connection",
    header: t("columns.connection"),
    filter: {
      type: "select",
      external: true,
      options: Object.values(CONNECTIONS).map((connection) => ({ value: connection, label: t(`connection.${connection}`) })),
      getValue: (entry) => entry.query.data?.connection,
    },
    accessor: (entry) => (
      <AgentCell entry={entry}>
        {(agent) => (
          <Badge variant="light" color={CONNECTION_COLORS[agent.connection]} data-testid="agent-connection">
            {connectionUnknown(agent) ? t("connection.unknown") : t(`connection.${agent.connection}`)}
          </Badge>
        )}
      </AgentCell>
    ),
  },
  { key: "models", header: t("columns.models"), accessor: (entry) => <AgentCell entry={entry}>{(agent) => modelsText(t, agent)}</AgentCell> },
  { key: "plugin", header: t("columns.plugin"), accessor: (entry) => <AgentCell entry={entry}>{(agent) => <PluginState agent={agent} />}</AgentCell> },
];

/** Every agent on the computer: installed or not, how it is connected, its models, and Nightshift in it. */
export const AgentsPage = () => {
  const { t } = useTranslation(NAMESPACES.agents);
  const { overview, entries, agents: list } = useAgents();
  const store = useStoreAgent();
  const [openHost, setOpenHost] = useState<ChatHost | null>(null);
  const [focusKey, setFocusKey] = useState(false);
  const hosts = entries.map((entry) => entry.host);
  const keyHosts = list.filter((agent) => agent.installed && agent.takesApiKey).map((agent) => agent.host);
  const savedKeyHosts = list.filter((agent) => agent.connection === CONNECTIONS.apiKey).map((agent) => agent.host);
  const installHosts = list.filter((agent) => agent.installed && agent.plugin.installable && !(agent.plugin.installed && agent.plugin.compatible)).map((agent) => agent.host);
  const hostEnum = (values: readonly string[]) => (values.length === 0 ? [""] : [...values]);
  const open = (host: ChatHost, withKey: boolean) => {
    setFocusKey(withKey);
    setOpenHost(host);
  };

  useAction(
    () => ({
      descriptor: {
        key: "agent.open",
        kind: ACTION_KINDS.navigate,
        description: "Open one agent: what it needs next, its API key, the Nightshift plugin in it and its models.",
        arguments: {
          type: "object",
          properties: { host: { type: "string", enum: hostEnum(hosts), description: "The agent." } },
          required: ["host"],
          additionalProperties: false,
        },
      },
      isAvailable: () => hosts.length > 0,
      run: (args) => { open(args.host as ChatHost, false); },
    }),
    [hosts.join("|")],
  );

  useAction(
    () => ({
      descriptor: {
        key: "agent.key.ask",
        kind: ACTION_KINDS.navigate,
        description: "Open the form where the person types an API key for an agent. A key never passes through an action or a chat.",
        arguments: {
          type: "object",
          properties: { host: { type: "string", enum: hostEnum(keyHosts), description: "The agent that should take the key." } },
          required: ["host"],
          additionalProperties: false,
        },
      },
      isAvailable: () => keyHosts.length > 0,
      run: (args) => { open(args.host as ChatHost, true); },
    }),
    [keyHosts.join("|")],
  );

  useAction(
    () => ({
      descriptor: {
        key: "agent.key.remove",
        kind: ACTION_KINDS.destructive,
        description: "Remove the API key saved for an agent; it goes back to its own sign-in.",
        arguments: {
          type: "object",
          properties: { host: { type: "string", enum: hostEnum(savedKeyHosts), description: "The agent." } },
          required: ["host"],
          additionalProperties: false,
        },
      },
      isAvailable: () => savedKeyHosts.length > 0,
      run: async (args) => {
        const agent = await removeKey(args.host as ChatHost);
        store(agent);
        return agent.connection;
      },
    }),
    [savedKeyHosts.join("|")],
  );

  useAction(
    () => ({
      descriptor: {
        key: "agent.plugin.install",
        kind: ACTION_KINDS.write,
        description: "Install the latest Nightshift into an agent, or update an older one, through the agent's own plugin command.",
        arguments: {
          type: "object",
          properties: { host: { type: "string", enum: hostEnum(installHosts), description: "The agent." } },
          required: ["host"],
          additionalProperties: false,
        },
      },
      isAvailable: () => installHosts.length > 0,
      run: async (args) => {
        const agent = await installPlugin(args.host as ChatHost);
        store(agent);
        return agent.plugin;
      },
    }),
    [installHosts.join("|")],
  );

  const columns = useMemo(() => agentColumns(t), [t]);
  const agentCard = useCallback((entry: AgentEntry) => <AgentCard entry={entry} />, []);
  const opened = entries.find((entry) => entry.host === openHost) ?? null;
  return (
    <Stack gap="lg">
      <PageHeading name={t("table")} />
      <QueryState isPending={overview.isPending} error={overview.error} hasData={overview.data !== undefined} onRetry={() => void overview.refetch()}>
        <CatalogTable<AgentEntry>
          tableId="agents"
          label={t("table")}
          rows={entries}
          rowKey={(entry) => entry.host}
          onRowClick={(entry) => { open(entry.host, false); }}
          columns={columns}
          card={agentCard}
        />
      </QueryState>
      <AgentDrawer entry={opened} keychainAvailable={overview.data?.keychainAvailable ?? false} focusKey={focusKey} onClose={() => { setOpenHost(null); }} />
    </Stack>
  );
};
