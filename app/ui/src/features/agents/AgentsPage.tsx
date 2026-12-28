import { useListColumns } from "@shared/table/list-columns";
import { IconRobot } from "@tabler/icons-react";
import type { AgentConnection, AgentInfo, AgentsOverview } from "@contracts/agents";
import { CONNECTION_IDS, CONNECTION_KINDS, CONNECTIONS, RUNTIME_STATES } from "@contracts/agents";
import { ACTION_KINDS } from "@contracts/catalog";
import { modelConnectionKey } from "@contracts/settings";
import { NAMESPACES } from "@core/constants";
import { Alert, Badge, Group, Loader, Skeleton, Stack, Text } from "@mantine/core";
import { HostMark } from "@shared/agents/HostMark";
import { agentNamed, connectionsSaid } from "@shared/agents/named-agent";
import { AGENT_STANDINGS, type AgentEntry, agentOn, connectionStanding, isAdded, useAgents } from "@shared/agents/use-agents";
import { useFailureText } from "@shared/api/failure";
import { useReason } from "@shared/api/reason";
import { ADD_PARAM, AGENT_PARAM, CONNECTION_PARAM, EDIT_PARAM } from "@shared/agents/paths";
import { useAction } from "@shared/catalog/context";
import { CatalogTable } from "@shared/table/CatalogTable";
import { CardTitle } from "@shared/table/CardTitle";
import { QueryState } from "@shared/ui/QueryState";
import { StateView } from "@shared/ui/StateView";
import { type ReactNode, useCallback, useMemo } from "react";
import { PageHeading, PagePrimary } from "@shared/ui/PageActions";
import type { ColumnInput } from "@adapttable/mantine";
import { useTranslation } from "react-i18next";
import type { NavigateOptions } from "react-router";
import { useAddressParams } from "@shared/hooks/use-address-params";
import { familiesOf } from "@shared/agents/model-families";
import { installPlugin, removeConnection } from "./api";
import { type AgentsT, installedText, PluginState, useEntryName, useStoreAgent } from "./parts";
import { AddConnection } from "./AddConnection";
import { AgentDialog } from "./AgentDialog";
import { enumOf, noneNamed, requiredTextArgument } from "@shared/catalog/arguments";

/** One of the person's connections: its agent, its id, and what the agent says of it once it has answered. */
interface Entry {
  readonly agent: AgentEntry;
  readonly id: string;
  readonly connection: AgentConnection | undefined;
}

const keyOf = ({ agent, id }: Entry): string => modelConnectionKey(agent.host, id);

/** The connections of an agent that are the person's: as it says itself, and until it answers those that were there before. */
const entriesOf = (agent: AgentEntry, remembered: AgentsOverview["remembered"]): Entry[] =>
  agent.query.data === undefined
    ? (remembered[agent.host] ?? []).map((id) => ({ agent, id, connection: undefined }))
    : agent.query.data.connections.filter(isAdded).map((connection) => ({ agent, id: connection.id, connection }));

/** An entry with what its agent answered; null until then. */
const answered = ({ agent, connection }: Entry): { readonly agent: AgentInfo; readonly connection: AgentConnection } | null =>
  agent.query.data === undefined || connection === undefined ? null : { agent: agent.query.data, connection };

/** An account beside the agent's own sign-in. */
const ACCOUNT = "account" as const;

/** How a connection reaches its provider, as its badge and the table's filter say it. */
const KIND_WORDS = { [CONNECTION_KINDS.signIn]: CONNECTIONS.subscription, [CONNECTION_KINDS.apiKey]: CONNECTIONS.apiKey, [CONNECTION_KINDS.custom]: CONNECTIONS.custom } as const;
/** What a connection is called by kind: an account is a sign-in like the agent's own, named apart. */
const wordOf = (connection: AgentConnection): (typeof KIND_WORDS)[keyof typeof KIND_WORDS] | typeof ACCOUNT => (connection.account === null ? KIND_WORDS[connection.kind] : ACCOUNT);
const KIND_COLORS = { [CONNECTION_KINDS.signIn]: "teal", [CONNECTION_KINDS.apiKey]: "blue", [CONNECTION_KINDS.custom]: "grape" } as const;

/** What kind of connection it is, and beside it what stands against using it now. */
const ConnectionBadges = ({ agent, connection }: Readonly<{ agent: AgentInfo; connection: AgentConnection }>) => {
  const { t } = useTranslation(NAMESPACES.agents);
  const standing = connectionStanding(agent, connection);
  /** What stands against it in a word: nothing while it is ready, and a key is refused where a sign-in is signed out. */
  const against = () => {
    if (standing === AGENT_STANDINGS.ready) return null;
    return standing === AGENT_STANDINGS.signedOut && connection.kind !== CONNECTION_KINDS.signIn ? "key-refused" : standing;
  };
  const words = against();
  return (
    <Group gap={6} data-testid="agent-connection">
      <Badge variant="light" color={KIND_COLORS[connection.kind]}>{t(`connection.${wordOf(connection)}`)}</Badge>
      {words !== null && (
        <Badge variant="light" color={standing === AGENT_STANDINGS.unknown ? "gray" : "orange"} data-standing={standing}>{t(`standing.${words}`)}</Badge>
      )}
    </Group>
  );
};

/** A cell of an entry: its own loading mark until its agent answers, and nothing once that failed. */
const EntryCell = ({ entry, children }: Readonly<{ entry: Entry; children: (agent: AgentInfo, connection: AgentConnection) => ReactNode }>) => {
  const { t } = useTranslation();
  const known = answered(entry);
  if (known !== null) return <>{children(known.agent, known.connection)}</>;
  if (entry.agent.query.isPending) return <Skeleton height={14} width={80} radius="sm" aria-label={t("states.loading")} data-testid="agent-loading" />;
  return null;
};

/** Nothing is known of the agent. One that was read before keeps its facts when a later look fails. */
const hasFailed = ({ agent }: Entry): boolean => agent.query.isError && agent.query.data === undefined;

/** The failed agent's reason, in the row's first data column; the window offers a retry. */
const AgentFailure = ({ entry }: Readonly<{ entry: Entry }>) => {
  const failure = useFailureText();
  return (
    <Text size="sm" c="red" data-testid="agent-failed">
      {failure(entry.agent.query.error)}
    </Text>
  );
};

/** How many models the connection has, counted as the pickers show them, each model's effort variants as one; one with none uses the agent's own default. */
const modelsText = (t: AgentsT, agent: AgentInfo, connection: AgentConnection): string => {
  const count = familiesOf(connection.models).length;
  return count === 0 && agent.installed ? t("models.ownDefault") : t("models.count", { count });
};

/** One connection's card: its agent and its name, how it is connected and how that stands, its models and Nightshift in the agent. */
const EntryCard = ({ entry }: Readonly<{ entry: Entry }>) => {
  const { t } = useTranslation(NAMESPACES.agents);
  const nameOf = useEntryName();
  const { agent, id, connection } = entry;
  return (
    <Stack gap="xs" data-testid="agent-card" data-connection={keyOf(entry)}>
      <Group gap={8} wrap="nowrap">
        <HostMark host={agent.host} />
        <CardTitle fw={600}>{nameOf(agent.host, id, connection)}</CardTitle>
      </Group>
      {hasFailed(entry) ? (
        <AgentFailure entry={entry} />
      ) : (
        <Text component="div" size="sm" c="dimmed">
          <EntryCell entry={entry}>{(info, own) => (info.installed ? `${installedText(t, info)} · ${modelsText(t, info, own)}` : installedText(t, info))}</EntryCell>
        </Text>
      )}
      <Group gap="xs">
        <EntryCell entry={entry}>{(info, own) => <ConnectionBadges agent={info} connection={own} />}</EntryCell>
        {/* An agent that is not on the computer has no Nightshift to speak of. */}
        {agent.query.data?.installed === true && <PluginState agent={agent.query.data} connection={connection} />}
      </Group>
    </Stack>
  );
};

/** The table's columns; each cell waits for its own agent's answer. */
const entryColumns = (t: AgentsT, nameHeader: string, nameOf: ReturnType<typeof useEntryName>): ColumnInput<Entry>[] => {
  const named = ({ agent, id, connection }: Entry) => nameOf(agent.host, id, connection);
  const kindOf = ({ connection }: Entry) => (connection === undefined ? undefined : wordOf(connection));
  return [
    { key: "host", header: nameHeader, sortable: true, sortValue: named, accessor: named },
    {
      key: "version",
      header: t("columns.installed"),
      sortable: true,
      sortValue: ({ agent }) => agent.query.data?.version,
      accessor: (entry) => (hasFailed(entry) ? <AgentFailure entry={entry} /> : <EntryCell entry={entry}>{(agent) => installedText(t, agent)}</EntryCell>),
    },
    {
      key: "connection",
      header: t("columns.connection"),
      sortable: true,
      sortValue: (entry) => kindOf(entry) ?? null,
      filter: {
        type: "select",
        external: true,
        options: ([...Object.values(KIND_WORDS), ACCOUNT] as const).map((kind) => ({ value: kind, label: t(`connection.${kind}`) })),
        getValue: kindOf,
      },
      accessor: (entry) => <EntryCell entry={entry}>{(agent, connection) => <ConnectionBadges agent={agent} connection={connection} />}</EntryCell>,
    },
    { key: "models", header: t("columns.models"), sortable: true, sortValue: ({ connection }) => connection?.models.length ?? 0, accessor: (entry) => <EntryCell entry={entry}>{(agent, connection) => modelsText(t, agent, connection)}</EntryCell> },
    { key: "plugin", header: t("columns.plugin"), sortable: true, sortValue: ({ agent, connection }) => (agent.query.data === undefined ? undefined : agentOn(agent.query.data, connection).plugin.version), accessor: (entry) => <EntryCell entry={entry}>{(agent, connection) => <PluginState agent={agent} connection={connection} />}</EntryCell> },
  ];
};

/** What the app's own runtime cannot do, said once above the agents; each agent's own facts stand whatever it says. */
const RuntimeNotice = ({ overview }: Readonly<{ overview: AgentsOverview }>) => {
  const { t } = useTranslation(NAMESPACES.agents);
  const reason = useReason();
  const { runtime, configProblem } = overview;
  return (
    <>
      {runtime.state !== RUNTIME_STATES.usable && (
        <Alert color={runtime.state === RUNTIME_STATES.missing ? "gray" : "orange"} data-testid="runtime-notice">
          <Text size="sm">{t(`runtime.${runtime.state}`)}</Text>
          {runtime.detail !== null && <Text size="xs" c="dimmed" dir="auto">{reason(runtime.detail, runtime.words ?? undefined)}</Text>}
        </Alert>
      )}
      {configProblem !== null && (
        <Alert color="orange">
          <Text size="sm">{t("configProblem")}</Text>
          <Text size="xs" c="dimmed" dir="ltr">{configProblem}</Text>
        </Alert>
      )}
    </>
  );
};

/** What the address holds of the page's windows. */
const WINDOW_PARAMS: readonly string[] = [AGENT_PARAM, CONNECTION_PARAM, EDIT_PARAM, ADD_PARAM];

/** The person's connections, a subscription or an API key each, and the button that adds one. */
export const AgentsPage = () => {
  const { t } = useTranslation(NAMESPACES.agents);
  const { overview, entries: agentEntries, agents: list } = useAgents({ fresh: true });
  const store = useStoreAgent();
  const nameOf = useEntryName();
  // What is open is in the address: a link leads straight to it, and Back closes it.
  const [params, setParams] = useAddressParams();
  const openHost = params.get(AGENT_PARAM);
  const hosts = agentEntries.map((entry) => entry.host);
  const keyHosts = list.filter((agent) => agent.installed && agent.takesApiKey).map((agent) => agent.host);
  const keysOf = (agent: AgentInfo) => agent.connections.filter((connection) => isAdded(connection) && connection.kind !== CONNECTION_KINDS.signIn);
  const lacksCopy = ({ plugin }: Pick<AgentInfo, "plugin">): boolean => plugin.installable && !(plugin.installed && plugin.compatible);
  const savedKeyHosts = list.filter((agent) => keysOf(agent).length > 0).map((agent) => agent.host);
  const savedKeys = list.flatMap((agent) => keysOf(agent).map((connection) => modelConnectionKey(agent.host, connection.id)));
  const installHosts = list.filter((agent) => agent.installed && [agent, ...agent.connections.flatMap(({ account }) => account ?? [])].some(lacksCopy)).map((agent) => agent.host);
  const show = (named: Readonly<Record<string, string>>, options?: NavigateOptions) => {
    setParams((current) => {
      const others = [...current].filter(([name]) => !WINDOW_PARAMS.includes(name));
      return new URLSearchParams([...others, ...Object.entries(named)]);
    }, options);
  };
  const forget = (...names: readonly string[]) => {
    setParams((current) => new URLSearchParams([...current].filter(([name]) => !names.includes(name))), { replace: true });
  };

  useAction(
    () => ({
      descriptor: {
        key: "agent.open",
        kind: ACTION_KINDS.navigate,
        description: "Open one agent: what it needs next, the Nightshift plugin in it, and its models on one connection.",
        arguments: {
          type: "object",
          properties: { host: { type: "string", enum: enumOf(hosts), description: "The agent." }, connection: { type: "string", description: "One of its connections, by its id; left out, its default one." } },
          required: ["host"],
          additionalProperties: false,
        },
      },
      isAvailable: () => hosts.length > 0,
      run: (args) => { show({ [AGENT_PARAM]: String(args.host), ...(args.connection === undefined ? {} : { [CONNECTION_PARAM]: requiredTextArgument(args, "connection") }) }); },
    }),
    [hosts.join("|")],
  );

  useAction(
    () => ({
      descriptor: {
        key: "agent.key.ask",
        kind: ACTION_KINDS.navigate,
        description: "Open the form where the person types an API key for an agent, which adds it beside the connections the agent has. A key never passes through an action or a chat.",
        arguments: {
          type: "object",
          properties: { host: { type: "string", enum: enumOf(keyHosts), description: "The agent that should take the key." } },
          required: ["host"],
          additionalProperties: false,
        },
      },
      isAvailable: () => keyHosts.length > 0,
      run: (args) => { show({ [ADD_PARAM]: String(args.host) }); },
    }),
    [keyHosts.join("|")],
  );

  useAction(
    () => ({
      descriptor: {
        key: "agent.key.remove",
        kind: ACTION_KINDS.destructive,
        description: "Take an API key of an agent off, with its name and the models added to it. What names it cannot run until another connection is picked.",
        arguments: {
          type: "object",
          properties: { host: { type: "string", enum: enumOf(savedKeyHosts), description: "The agent." }, connection: { type: "string", description: "The connection the key is saved for, by its id; needed when the agent has several." } },
          required: ["host"],
          additionalProperties: false,
        },
      },
      isAvailable: () => savedKeyHosts.length > 0,
      run: async (args) => {
        const agent = agentNamed(list, requiredTextArgument(args, "host"));
        const keys = keysOf(agent);
        const named = args.connection === undefined ? undefined : requiredTextArgument(args, "connection");
        const only = keys.length === 1 ? keys[0] : undefined;
        const found = named === undefined ? only : keys.find((each) => each.id === named);
        if (found === undefined) throw noneNamed(`API key of ${agent.host}`, named ?? "", connectionsSaid(keys));
        const left = await removeConnection(agent.host, found.id);
        store(left);
        return { removed: modelConnectionKey(agent.host, found.id), defaultConnection: left.defaultConnection };
      },
    }),
    [savedKeys.join("|")],
  );

  useAction(
    () => ({
      descriptor: {
        key: "agent.plugin.install",
        kind: ACTION_KINDS.write,
        description: "Install the latest Nightshift into an agent, or update an older one, through the agent's own plugin command.",
        arguments: {
          type: "object",
          properties: { host: { type: "string", enum: enumOf(installHosts), description: "The agent." }, connection: { type: "string", description: "The account to install it into, by its id; left out, the agent's own settings." } },
          required: ["host"],
          additionalProperties: false,
        },
      },
      isAvailable: () => installHosts.length > 0,
      run: async (args) => {
        const agent = await installPlugin(String(args.host), args.connection === undefined ? undefined : requiredTextArgument(args, "connection"));
        store(agent);
        return agentOn(agent, agent.connections.find(({ id }) => id === args.connection)).plugin;
      },
    }),
    [installHosts.join("|")],
  );

  const remembered = overview.data?.remembered;
  const entries = agentEntries.flatMap((agent) => entriesOf(agent, remembered ?? {}));
  const isAsking = agentEntries.some(({ query }) => query.isPending);
  /** An agent that may be on this computer too: it has not answered, and nothing of it is remembered to show meanwhile. */
  const isLooking = agentEntries.some(({ host, query }) => query.isPending && (remembered?.[host] ?? []).length === 0);
  /** An agent that cannot be read and of which nothing is remembered has no entry to say so on. */
  const silent = agentEntries.filter(({ host, query }) => query.isError && query.data === undefined && (remembered?.[host] ?? []).length === 0);
  const { name: nameHeader } = useListColumns();
  const columns = useMemo(() => entryColumns(t, nameHeader, nameOf), [t, nameHeader, overview.data]);
  const entryCard = useCallback((entry: Entry) => <EntryCard entry={entry} />, []);
  const openedAgent = agentEntries.find((entry) => entry.host === openHost);
  const add = () => { show({ [ADD_PARAM]: "" }); };
  return (
    <Stack gap="lg">
      <PageHeading name={t("table")} info={t("about")} />
      <PagePrimary label={t("add.title")} onClick={add} />
      {overview.data !== undefined && <RuntimeNotice overview={overview.data} />}
      <QueryState isPending={overview.isPending || (entries.length === 0 && isAsking)} error={overview.error} hasData={overview.data !== undefined && !(entries.length === 0 && isAsking)} onRetry={() => void overview.refetch()}>
        {entries.length === 0 ? (
          <StateView state={{ kind: "empty", icon: IconRobot, title: t("noneYetTitle"), message: t("noneYet"), action: { label: t("add.title"), onClick: add } }} />
        ) : (
          <CatalogTable<Entry>
            tableId="agents"
            label={t("table")}
            rows={entries}
            rowKey={keyOf}
            onRowClick={(entry) => { show({ [AGENT_PARAM]: entry.agent.host, [CONNECTION_PARAM]: entry.id }); }}
            columns={columns}
            card={entryCard}
          />
        )}
        {entries.length > 0 && isLooking && (
          <Group gap="xs" role="status">
            <Loader size="xs" aria-hidden />
            <Text size="sm" c="dimmed">{t("looking")}</Text>
          </Group>
        )}
        {silent.map(({ host, query }) => (
          <StateView key={host} state={{ kind: "failed", message: t("unread", { agent: nameOf(host, CONNECTION_IDS.signIn, undefined) }), onRetry: () => { void query.refetch(); } }} />
        ))}
      </QueryState>
      <AgentDialog
        opened={openedAgent === undefined ? null : { entry: openedAgent, connection: params.get(CONNECTION_PARAM) }}
        keychainAvailable={overview.data?.keychainAvailable ?? false}
        isEditAsked={params.has(EDIT_PARAM)}
        onEditOpen={() => { forget(EDIT_PARAM); }}
        onRemoved={() => { forget(...WINDOW_PARAMS); }}
        onClose={() => { forget(...WINDOW_PARAMS); }}
      />
      <AddConnection
        entries={agentEntries}
        host={params.get(ADD_PARAM)}
        keychainAvailable={overview.data?.keychainAvailable ?? false}
        onPick={(host) => { show({ [ADD_PARAM]: host }, { replace: true }); }}
        onAdded={(host, connection) => { show({ [AGENT_PARAM]: host, [CONNECTION_PARAM]: connection }, { replace: true }); }}
        onClose={() => { forget(ADD_PARAM); }}
      />
    </Stack>
  );
};
