import type { AgentInfo, AgentsResponse } from "@contracts/agents";
import { CONNECTIONS, PLUGIN_COMPATIBLE_FROM, SIGN_IN_STATES } from "@contracts/agents";
import { ACTION_KINDS } from "@contracts/catalog";
import type { ChatHost } from "@contracts/chat";
import { NAMESPACES, QUERY_KEYS } from "@core/constants";
import { Anchor, Badge, Button, Drawer, Group, Modal, PasswordInput, ScrollArea, Stack, Text, Title } from "@mantine/core";
import { useAgents } from "@shared/agents/use-agents";
import { ApiError } from "@shared/api/client";
import { clickCall, useAction, useCatalog } from "@shared/catalog/context";
import { CatalogTable } from "@shared/table/CatalogTable";
import { PageToolbar } from "@shared/ui/PageToolbar";
import { QueryState } from "@shared/ui/QueryState";
import { StateView } from "@shared/ui/StateView";
import { useQueryClient } from "@tanstack/react-query";
import { type ReactNode, useState } from "react";
import { useTranslation } from "react-i18next";
import { installPlugin, removeKey, saveKey } from "./api";

const CONNECTION_COLORS: Readonly<Record<AgentInfo["connection"], string>> = {
  [CONNECTIONS.subscription]: "teal",
  [CONNECTIONS.apiKey]: "blue",
  [CONNECTIONS.none]: "gray",
};

/** The agent's CLI did not say whether it is signed in, and no key is saved: the app cannot tell how it connects. */
const connectionUnknown = (agent: AgentInfo) => agent.connection === CONNECTIONS.none && agent.signedIn === SIGN_IN_STATES.unknown;

/** Turns a failed call into words for the part of the screen that made it. */
const useFailure = () => {
  const { t } = useTranslation();
  return (cause: unknown) => (cause instanceof ApiError ? t(`errors.${cause.code}`) : String(cause));
};

/** Keeps the agents list current from an answer that already carries it. */
const useStoreAgents = () => {
  const queryClient = useQueryClient();
  return (response: AgentsResponse) => queryClient.setQueryData(QUERY_KEYS.agents, response);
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
  const failure = useFailure();
  const store = useStoreAgents();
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
        (response) => {
          setKey("");
          store(response);
        },
        (cause: unknown) => setError(failure(cause)),
      )
      .finally(() => setBusy(false));
  };
  const remove = () => {
    setError(null);
    catalog.execute(clickCall("agent.key.remove", { host: agent.host })).then(
      (receipt) => {
        if (receipt.status !== "executed") setError(receipt.detail ?? receipt.reason ?? receipt.status);
      },
      (cause: unknown) => setError(failure(cause)),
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
            onChange={(event) => setKey(event.currentTarget.value)}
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
          if (receipt.status !== "executed") setError(receipt.detail ?? receipt.reason ?? receipt.status);
        },
        (cause: unknown) => setError(failure(cause)),
      )
      .finally(() => setBusy(false));
  };

  return (
    <Stack gap="xs">
      <Text size="sm">
        {!plugin.installed
          ? t("plugin.missingLine", { agent: name })
          : plugin.compatible
            ? t("plugin.installedLine", { version: plugin.version ?? "" })
            : t("plugin.oldLine", { version: plugin.version ?? "", min: PLUGIN_COMPATIBLE_FROM })}
      </Text>
      {!current && agent.installed && (plugin.installable ? (
        <Group>
          <Button size="xs" onClick={() => setAsking(true)} loading={busy}>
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
      <Modal opened={asking} onClose={() => setAsking(false)} title={t("plugin.confirmTitle", { agent: name })} centered>
        <Stack gap="md">
          <Text size="sm">{t("plugin.confirmBody", { agent: name })}</Text>
          <Group justify="flex-end">
            <Button variant="default" onClick={() => setAsking(false)}>
              {t("actions.cancel", { ns: NAMESPACES.common })}
            </Button>
            <Button onClick={install}>{t("plugin.confirm")}</Button>
          </Group>
        </Stack>
      </Modal>
    </Stack>
  );
};

/** One agent: what it needs next, its key, the Nightshift plugin in it, and its models. */
const AgentDrawer = ({ agent, keychainAvailable, focusKey, onClose }: Readonly<{ agent: AgentInfo | null; keychainAvailable: boolean; focusKey: boolean; onClose: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.agents);
  if (agent === null) return <Drawer opened={false} onClose={onClose} />;
  const name = t(`hosts.${agent.host}`);
  const needsSignIn = agent.installed && agent.signedIn === SIGN_IN_STATES.no && agent.connection === CONNECTIONS.none;
  return (
    <Drawer opened onClose={onClose} position="right" size="lg" title={name}>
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
    </Drawer>
  );
};

/** Every agent on the computer: installed or not, how it is connected, its models, and Nightshift in it. */
export const AgentsPage = () => {
  const { t } = useTranslation(NAMESPACES.agents);
  const agents = useAgents();
  const store = useStoreAgents();
  const [openHost, setOpenHost] = useState<ChatHost | null>(null);
  const [focusKey, setFocusKey] = useState(false);
  const list = agents.data?.agents ?? [];
  const hosts = list.map((agent) => agent.host);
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
      run: (args) => open(args["host"] as ChatHost, false),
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
      run: (args) => open(args["host"] as ChatHost, true),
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
        const response = await removeKey(args["host"] as ChatHost);
        store(response);
        return response.agents.find((agent) => agent.host === args["host"])?.connection;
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
        const response = await installPlugin(args["host"] as ChatHost);
        store(response);
        return response.agents.find((agent) => agent.host === args["host"])?.plugin;
      },
    }),
    [installHosts.join("|")],
  );

  const opened = list.find((agent) => agent.host === openHost) ?? null;
  return (
    <Stack gap="md">
      <PageToolbar />
      <QueryState isPending={agents.isPending} error={agents.error} onRetry={() => void agents.refetch()}>
        <CatalogTable<AgentInfo>
          tableId="agents"
          label={t("table")}
          rows={list}
          rowKey={(agent) => agent.host}
          onRowClick={(agent) => open(agent.host, false)}
          columns={[
            { key: "host", header: t("columns.agent"), sortable: true, accessor: (agent) => t(`hosts.${agent.host}`) },
            {
              key: "version",
              header: t("columns.installed"),
              accessor: (agent) =>
                !agent.installed ? t("installed.no") : agent.version === null ? t("installed.noVersion") : t("installed.version", { version: agent.version }),
            },
            {
              key: "connection",
              header: t("columns.connection"),
              accessor: (agent) => (
                <Badge variant="light" color={CONNECTION_COLORS[agent.connection]} data-testid="agent-connection">
                  {connectionUnknown(agent) ? t("connection.unknown") : t(`connection.${agent.connection}`)}
                </Badge>
              ),
            },
            { key: "models", header: t("columns.models"), accessor: (agent) => t("models.count", { count: agent.models.length }) },
            { key: "plugin", header: t("columns.plugin"), accessor: (agent) => <PluginState agent={agent} /> },
          ]}
        />
      </QueryState>
      <AgentDrawer agent={opened} keychainAvailable={agents.data?.keychainAvailable ?? false} focusKey={focusKey} onClose={() => setOpenHost(null)} />
    </Stack>
  );
};
