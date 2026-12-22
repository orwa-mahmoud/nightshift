import type { AgentInfo, AgentsOverview } from "@contracts/agents";
import { CONNECTIONS, CONNECTION_IDS, RUNTIME_STATES, SIGN_IN_STATES } from "@contracts/agents";
import { ACTION_KINDS } from "@contracts/catalog";
import { MODEL_ROLES } from "@contracts/settings";
import { NAMESPACES, QUERY_KEYS } from "@core/constants";
import { Alert, Autocomplete, Badge, Button, Group, Skeleton, Stack, Text } from "@mantine/core";
import { type AgentEntry, useAgentTitle, useAgents, useModelChoices } from "@shared/agents/use-agents";
import { useFailureText } from "@shared/api/failure";
import { useAction } from "@shared/catalog/context";
import { CatalogTable } from "@shared/table/CatalogTable";
import { CardTitle } from "@shared/table/CardTitle";
import { QueryState } from "@shared/ui/QueryState";
import { useQueryClient } from "@tanstack/react-query";
import { type ReactNode, useCallback, useMemo, useState } from "react";
import { PageHeading } from "@shared/ui/PageActions";
import { IconRobot } from "@tabler/icons-react";
import type { ColumnInput } from "@adapttable/mantine";
import { useTranslation } from "react-i18next";
import { familiesOf } from "@shared/agents/model-families";
import { Section } from "@shared/ui/Section";
import { installPlugin, removeKey, setScheduleDefault } from "./api";
import { type AgentsT, Failure, installedText, PluginState, useStoreAgent } from "./parts";
import { AgentDialog } from "./AgentDialog";
import { enumOf } from "@shared/catalog/arguments";

const CONNECTION_COLORS: Readonly<Record<AgentInfo["connection"], string>> = {
  [CONNECTIONS.subscription]: "teal",
  [CONNECTIONS.apiKey]: "blue",
  [CONNECTIONS.custom]: "grape",
  [CONNECTIONS.none]: "gray",
};

/** The agent's CLI did not say whether it is signed in, and no key is saved: the app cannot tell how it connects. */
const connectionUnknown = (agent: AgentInfo) => agent.connection === CONNECTIONS.none && agent.signedIn === SIGN_IN_STATES.unknown;

/** A cell of an agent's row: its own loading mark until that agent answers, and nothing once it failed. */
const AgentCell = ({ entry, children }: Readonly<{ entry: AgentEntry; children: (agent: AgentInfo) => ReactNode }>) => {
  const { t } = useTranslation();
  if (entry.query.data !== undefined) return <>{children(entry.query.data)}</>;
  if (entry.query.isPending) return <Skeleton height={14} width={80} radius="sm" aria-label={t("states.loading")} data-testid="agent-loading" />;
  return null;
};

/** Nothing is known of the agent. One that was read before keeps its facts when a later look fails. */
const hasFailed = (entry: AgentEntry): boolean => entry.query.isError && entry.query.data === undefined;

/** The failed agent's reason, in the row's first data column; the dialog offers a retry. */
const AgentFailure = ({ entry }: Readonly<{ entry: AgentEntry }>) => {
  const failure = useFailureText();
  return (
    <Text size="sm" c="red" data-testid="agent-failed">
      {failure(entry.query.error)}
    </Text>
  );
};

/**
 * How many models the agent's default connection has, counted as the pickers show them, each
 * model's effort variants as one; an installed agent with none uses its own default.
 */
const modelsText = (t: AgentsT, agent: AgentInfo): string => {
  const listed = agent.connections.find((connection) => connection.id === agent.defaultConnection)?.models ?? [];
  const count = listed.length > 0 ? familiesOf(listed).length : agent.models.length;
  return count === 0 && agent.installed ? t("models.ownDefault") : t("models.count", { count });
};

/** One agent's card: its name and Nightshift in it, whether it is installed, how it is connected and its models. */
const AgentCard = ({ entry }: Readonly<{ entry: AgentEntry }>) => {
  const { t } = useTranslation(NAMESPACES.agents);
  const title = useAgentTitle();
  return (
    <Stack gap="xs" data-testid="agent-card">
      <Group gap={8} wrap="nowrap">
        <IconRobot size={18} color="var(--mantine-primary-color-filled)" style={{ flex: "none" }} />
        <CardTitle fw={600}>{title(entry.host)}</CardTitle>
      </Group>
      {hasFailed(entry) ? (
        <AgentFailure entry={entry} />
      ) : (
        <Text component="div" size="sm" c="dimmed">
          <AgentCell entry={entry}>{(agent) => installedText(t, agent)}</AgentCell>
        </Text>
      )}
      {/* An agent that is not on the computer has no Nightshift to speak of. */}
      <AgentCell entry={entry}>{(agent) => (agent.installed ? <PluginState agent={agent} /> : null)}</AgentCell>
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
const agentColumns = (t: AgentsT, title: (host: string) => string): ColumnInput<AgentEntry>[] => [
  { key: "host", header: t("columns.agent"), sortable: true, sortValue: (entry) => title(entry.host), accessor: (entry) => title(entry.host) },
  {
    key: "version",
    header: t("columns.installed"),
    accessor: (entry) =>
      hasFailed(entry) ? (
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
    sortable: true,
    sortValue: (entry) => entry.query.data?.connection ?? "",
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
  { key: "models", header: t("columns.models"), sortable: true, sortValue: (entry) => entry.query.data?.models.length ?? 0, accessor: (entry) => <AgentCell entry={entry}>{(agent) => modelsText(t, agent)}</AgentCell> },
  { key: "plugin", header: t("columns.plugin"), accessor: (entry) => <AgentCell entry={entry}>{(agent) => <PluginState agent={agent} />}</AgentCell> },
];

/** What the app's own runtime cannot do, said once above the agents; each agent's own facts stand whatever it says. */
const RuntimeNotice = ({ overview }: Readonly<{ overview: AgentsOverview }>) => {
  const { t } = useTranslation(NAMESPACES.agents);
  const { runtime, configProblem } = overview;
  return (
    <>
      {runtime.state !== RUNTIME_STATES.usable && (
        <Alert color={runtime.state === RUNTIME_STATES.missing ? "gray" : "orange"} data-testid="runtime-notice">
          <Text size="sm">{t(`runtime.${runtime.state}`)}</Text>
          {runtime.detail !== null && <Text size="xs" c="dimmed" dir="ltr">{runtime.detail}</Text>}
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

/** What a schedule that names no agent runs on: one of the agents' seats, or anything typed. */
const ScheduleDefault = ({ overview }: Readonly<{ overview: AgentsOverview }>) => {
  const { t } = useTranslation(NAMESPACES.agents);
  const queryClient = useQueryClient();
  const choices = useModelChoices({ connections: true, role: MODEL_ROLES.coordinator, keep: [overview.scheduleDefault] });
  const [seat, setSeat] = useState(overview.scheduleDefault ?? "");
  const [busy, setBusy] = useState(false);
  const [failed, setFailed] = useState<unknown>(null);
  const save = () => {
    setFailed(null);
    setBusy(true);
    setScheduleDefault(seat.trim() === "" ? null : seat.trim())
      .then(
        (saved) => queryClient.setQueryData(QUERY_KEYS.agents, saved),
        (cause: unknown) => { setFailed(cause); },
      )
      .finally(() => { setBusy(false); });
  };
  return (
    <Stack gap="xs">
      <Group align="flex-end" gap="xs">
        <Autocomplete style={{ flex: 1 }} aria-label={t("scheduleDefault.title")} placeholder={t("scheduleDefault.first")} description={t("scheduleDefault.hint")} data={choices.map((choice) => choice.value)} value={seat} onChange={setSeat} dir="ltr" />
        <Button size="sm" variant="light" loading={busy} disabled={seat.trim() === (overview.scheduleDefault ?? "")} onClick={save}>
          {t("scheduleDefault.save")}
        </Button>
      </Group>
      {failed !== null && <Failure cause={failed} />}
    </Stack>
  );
};

/** Every agent on the computer: installed or not, how it is connected, its models, and Nightshift in it. */
export const AgentsPage = () => {
  const { t } = useTranslation(NAMESPACES.agents);
  const { overview, entries, agents: list } = useAgents({ fresh: true });
  const store = useStoreAgent();
  const title = useAgentTitle();
  const [openHost, setOpenHost] = useState<string | null>(null);
  const [focusKey, setFocusKey] = useState(false);
  const hosts = entries.map((entry) => entry.host);
  const keyHosts = list.filter((agent) => agent.installed && agent.takesApiKey).map((agent) => agent.host);
  const savedKeyHosts = list.filter((agent) => agent.connection === CONNECTIONS.apiKey).map((agent) => agent.host);
  const installHosts = list.filter((agent) => agent.installed && agent.plugin.installable && !(agent.plugin.installed && agent.plugin.compatible)).map((agent) => agent.host);
  const open = (host: string, withKey: boolean) => {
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
          properties: { host: { type: "string", enum: enumOf(hosts), description: "The agent." } },
          required: ["host"],
          additionalProperties: false,
        },
      },
      isAvailable: () => hosts.length > 0,
      run: (args) => { open(String(args.host), false); },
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
          properties: { host: { type: "string", enum: enumOf(keyHosts), description: "The agent that should take the key." } },
          required: ["host"],
          additionalProperties: false,
        },
      },
      isAvailable: () => keyHosts.length > 0,
      run: (args) => { open(String(args.host), true); },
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
          properties: { host: { type: "string", enum: enumOf(savedKeyHosts), description: "The agent." } },
          required: ["host"],
          additionalProperties: false,
        },
      },
      isAvailable: () => savedKeyHosts.length > 0,
      run: async (args) => {
        const agent = await removeKey(String(args.host), CONNECTION_IDS.apiKey);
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
          properties: { host: { type: "string", enum: enumOf(installHosts), description: "The agent." } },
          required: ["host"],
          additionalProperties: false,
        },
      },
      isAvailable: () => installHosts.length > 0,
      run: async (args) => {
        const agent = await installPlugin(String(args.host));
        store(agent);
        return agent.plugin;
      },
    }),
    [installHosts.join("|")],
  );

  const columns = useMemo(() => agentColumns(t, title), [t, overview.data]);
  const agentCard = useCallback((entry: AgentEntry) => <AgentCard entry={entry} />, []);
  const opened = entries.find((entry) => entry.host === openHost) ?? null;
  return (
    <Stack gap="lg">
      <PageHeading name={t("table")} />
      {overview.data !== undefined && <RuntimeNotice overview={overview.data} />}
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
      {overview.data !== undefined && (
        <Section title={t("scheduleDefault.title")}>
          <ScheduleDefault overview={overview.data} />
        </Section>
      )}
      <AgentDialog entry={opened} keychainAvailable={overview.data?.keychainAvailable ?? false} focusKey={focusKey} onClose={() => { setOpenHost(null); }} />
    </Stack>
  );
};
