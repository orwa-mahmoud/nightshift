import type { AgentConnection, AgentInfo, AgentModel, AgentRefusal, AgentsOverview } from "@contracts/agents";
import { AGENT_REFUSALS, CONNECTIONS, CONNECTION_IDS, CONNECTION_KINDS, HOOK_STATES, ORIGINS, PLUGIN_COMPATIBLE_FROM, PLUGIN_STATES, RUNTIME_STATES, SIGN_IN_STATES } from "@contracts/agents";
import { ACTION_KINDS } from "@contracts/catalog";
import { MODEL_ROLES } from "@contracts/settings";
import { NAMESPACES, QUERY_KEYS } from "@core/constants";
import { Alert, Anchor, Autocomplete, Badge, Button, Drawer, Group, Modal, NumberInput, Paper, PasswordInput, Select, Skeleton, Stack, Text, Textarea, TextInput, Title } from "@mantine/core";
import { type AgentEntry, connectionLabel, isSetUp, useAgentTitle, useAgents, useModelChoices } from "@shared/agents/use-agents";
import { ApiError } from "@shared/api/client";
import { clickCall, useAction, useCatalog } from "@shared/catalog/context";
import { useFormat } from "@shared/format";
import { CatalogTable } from "@shared/table/CatalogTable";
import { CardTitle } from "@shared/table/CardTitle";
import { QueryState } from "@shared/ui/QueryState";
import { StateView } from "@shared/ui/StateView";
import { useQueryClient } from "@tanstack/react-query";
import { type ReactNode, useCallback, useMemo, useState } from "react";
import { PageHeading } from "@shared/ui/PageActions";
import { IconRobot } from "@tabler/icons-react";
import type { ColumnInput } from "@adapttable/mantine";
import type { TFunction } from "i18next";
import { useTranslation } from "react-i18next";
import { installPlugin, removeConnection, removeKey, removeModel, saveConnection, saveKey, saveModel, setDefaultConnection, setScheduleDefault } from "./api";
import { useReceiptProblem } from "@shared/catalog/receipt-problem";

const CONNECTION_COLORS: Readonly<Record<AgentInfo["connection"], string>> = {
  [CONNECTIONS.subscription]: "teal",
  [CONNECTIONS.apiKey]: "blue",
  [CONNECTIONS.custom]: "grape",
  [CONNECTIONS.none]: "gray",
};

/** The agent's CLI did not say whether it is signed in, and no key is saved: the app cannot tell how it connects. */
const connectionUnknown = (agent: AgentInfo) => agent.connection === CONNECTIONS.none && agent.signedIn === SIGN_IN_STATES.unknown;

type AgentsT = TFunction<typeof NAMESPACES.agents>;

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
  const { plugin } = agent;
  if (plugin.state === PLUGIN_STATES.skillsOnly) return <Badge variant="light" color="orange">{t("plugin.skillsOnly")}</Badge>;
  if (plugin.state === PLUGIN_STATES.unusable) return <Badge variant="light" color="orange">{t("plugin.unusable")}</Badge>;
  if (plugin.state === PLUGIN_STATES.unknown) return <Badge variant="light" color="yellow">{t("plugin.unknown")}</Badge>;
  if (!plugin.installed) return <Badge variant="light" color="gray">{t("plugin.missing")}</Badge>;
  if (!plugin.compatible) return <Badge variant="light" color="orange">{t("plugin.old", { min: PLUGIN_COMPATIBLE_FROM })}</Badge>;
  return (
    <Badge variant="light" color="teal">
      {plugin.version === null ? t("plugin.currentNoVersion") : t("plugin.current", { version: plugin.version })}
    </Badge>
  );
};

/** The reason a refused change names, when the page has words for it. */
const refusalOf = (cause: unknown): AgentRefusal | null => {
  if (!(cause instanceof ApiError) || typeof cause.body !== "object" || cause.body === null || !("reason" in cause.body)) return null;
  const { reason } = cause.body;
  return Object.values(AGENT_REFUSALS).find((candidate) => candidate === reason) ?? null;
};

/** A call's failure in the person's words: why the change was refused when the server named a reason, else what went wrong. */
const Failure = ({ cause }: Readonly<{ cause: unknown }>) => {
  const { t } = useTranslation(NAMESPACES.agents);
  const failure = useFailure();
  const reason = refusalOf(cause);
  return <StateView state={{ kind: "failed", message: reason === null ? failure(cause) : t(`refused.${reason}`) }} />;
};

/** Runs one change to an agent, keeps its row current from the answer, and holds the failure for the form that asked. */
const useAgentChange = () => {
  const store = useStoreAgent();
  const [busy, setBusy] = useState(false);
  const [failed, setFailed] = useState<unknown>(null);
  const run = (work: () => Promise<AgentInfo>, then?: () => void) => {
    setFailed(null);
    setBusy(true);
    work()
      .then(
        (agent) => {
          store(agent);
          then?.();
        },
        (cause: unknown) => { setFailed(cause); },
      )
      .finally(() => { setBusy(false); });
  };
  return { run, busy, failed };
};

/** A connection's key: saved in the keychain from this form, never shown again. */
const KeyField = ({ agent, connection, keychainAvailable, focusKey }: Readonly<{ agent: AgentInfo; connection: AgentConnection; keychainAvailable: boolean; focusKey: boolean }>) => {
  const { t } = useTranslation(NAMESPACES.agents);
  const change = useAgentChange();
  const [key, setKey] = useState("");
  if (connection.keyVariable === null) return null;
  if (!keychainAvailable) return <Text size="sm" c="dimmed">{t("key.noKeychain")}</Text>;
  const name = connectionLabel(connection);
  return (
    <Stack gap="xs">
      {connection.hasKey === true ? (
        <Group justify="space-between" align="center">
          <Text size="sm">{connection.id === CONNECTION_IDS.apiKey ? t("key.saved", { agent: agent.title }) : t("connections.keySaved")}</Text>
          <Button size="xs" color="red" variant="light" loading={change.busy} onClick={() => { change.run(() => removeKey(agent.host, connection.id)); }}>
            {t("key.remove")}
          </Button>
        </Group>
      ) : (
        <Group align="flex-end" gap="xs">
          <PasswordInput
            style={{ flex: 1 }}
            label={connection.id === CONNECTION_IDS.apiKey ? t("key.label", { agent: agent.title }) : t("connections.keyLabel", { connection: name })}
            description={t("key.hint", { agent: agent.title })}
            value={key}
            onChange={(event) => { setKey(event.currentTarget.value); }}
            autoComplete="off"
            data-autofocus={focusKey ? true : undefined}
            dir="ltr"
          />
          <Button size="sm" loading={change.busy} disabled={key.trim() === ""} onClick={() => { change.run(() => saveKey(agent.host, connection.id, key.trim()), () => { setKey(""); }); }}>
            {t("key.save")}
          </Button>
        </Group>
      )}
      {change.failed !== null && <Failure cause={change.failed} />}
    </Stack>
  );
};

const listOf = (text: string): string[] => text.split(",").map((part) => part.trim()).filter((part) => part !== "");

/** A model's own settings: the person's name for it, its window, what it can do and the effort levels it takes. */
const ModelForm = ({ agent, connection, model, onDone }: Readonly<{ agent: AgentInfo; connection: AgentConnection; model: AgentModel | null; onDone: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.agents);
  const change = useAgentChange();
  const [id, setId] = useState(model?.id ?? "");
  const [alias, setAlias] = useState(model?.alias ?? "");
  const [window, setWindow] = useState<number | string>(model?.contextWindow ?? "");
  const [capabilities, setCapabilities] = useState((model?.capabilities ?? []).join(", "));
  const [efforts, setEfforts] = useState((model?.efforts ?? []).join(", "));
  const save = () => {
    change.run(
      () =>
        saveModel(agent.host, connection.id, id.trim(), {
          ...(alias.trim() === "" ? {} : { alias: alias.trim() }),
          ...(typeof window === "number" ? { contextWindow: window } : {}),
          ...(listOf(capabilities).length === 0 ? {} : { capabilities: listOf(capabilities) }),
          ...(listOf(efforts).length === 0 ? {} : { efforts: listOf(efforts) }),
        }),
      onDone,
    );
  };
  return (
    <Stack gap="xs">
      {model === null && <TextInput label={t("models.id")} description={t("models.addHint", { agent: agent.title })} value={id} onChange={(event) => { setId(event.currentTarget.value); }} dir="ltr" data-autofocus />}
      <TextInput label={t("models.alias")} value={alias} onChange={(event) => { setAlias(event.currentTarget.value); }} />
      <NumberInput label={t("models.window")} min={1} value={window} onChange={setWindow} />
      <TextInput label={t("models.capabilities")} description={t("models.listHint")} value={capabilities} onChange={(event) => { setCapabilities(event.currentTarget.value); }} dir="ltr" />
      <TextInput label={t("models.efforts")} description={t("models.listHint")} value={efforts} onChange={(event) => { setEfforts(event.currentTarget.value); }} dir="ltr" />
      <Group justify="flex-end">
        <Button size="xs" loading={change.busy} disabled={id.trim() === ""} onClick={save}>
          {t("models.save")}
        </Button>
      </Group>
      {change.failed !== null && <Failure cause={change.failed} />}
    </Stack>
  );
};

/** One model of a connection: its id, what the person calls it, its window and where it came from. */
const ModelRow = ({ agent, connection, model }: Readonly<{ agent: AgentInfo; connection: AgentConnection; model: AgentModel }>) => {
  const { t } = useTranslation(NAMESPACES.agents);
  const format = useFormat();
  const change = useAgentChange();
  const [editing, setEditing] = useState(false);
  const written = model.origin === ORIGINS.configured || model.alias !== null;
  return (
    <Stack gap={4} data-testid="agent-model">
      <Group justify="space-between" wrap="nowrap" gap="xs">
        <Group gap={6} wrap="wrap" style={{ minWidth: 0 }}>
          <Badge variant="default" tt="none" dir="ltr">
            {model.id}
          </Badge>
          {model.alias !== null && <Text size="sm">{model.alias}</Text>}
          {model.default && <Badge size="xs" variant="light">{t("models.isDefault")}</Badge>}
          {model.origin === ORIGINS.configured && <Badge size="xs" variant="light" color="grape">{t("models.configured")}</Badge>}
          {model.contextWindow !== null && <Text size="xs" c="dimmed">{t("models.windowOf", { tokens: format.number(model.contextWindow) })}</Text>}
          {model.efforts.length > 0 && <Text size="xs" c="dimmed" dir="ltr">{model.efforts.join(" · ")}</Text>}
        </Group>
        <Group gap={4} wrap="nowrap">
          <Button size="compact-xs" variant="subtle" onClick={() => { setEditing((open) => !open); }}>
            {t("models.edit")}
          </Button>
          {written && (
            <Button size="compact-xs" variant="subtle" color="red" loading={change.busy} onClick={() => { change.run(() => removeModel(agent.host, connection.id, model.id)); }}>
              {t("models.forget")}
            </Button>
          )}
        </Group>
      </Group>
      {editing && <ModelForm agent={agent} connection={connection} model={model} onDone={() => { setEditing(false); }} />}
      {change.failed !== null && <Failure cause={change.failed} />}
    </Stack>
  );
};

/** One connection: how it reaches its provider, its key, and its models. */
const ConnectionCard = ({ agent, connection, keychainAvailable, focusKey }: Readonly<{ agent: AgentInfo; connection: AgentConnection; keychainAvailable: boolean; focusKey: boolean }>) => {
  const { t } = useTranslation(NAMESPACES.agents);
  const change = useAgentChange();
  const [adding, setAdding] = useState(false);
  const settings = Object.keys(connection.environment);
  return (
    <Paper withBorder p="sm" radius="md" data-testid="agent-connection-card">
      <Stack gap="xs">
        <Group justify="space-between" wrap="nowrap">
          <Group gap={6} wrap="wrap">
            <Text fw={600} size="sm">
              {connectionLabel(connection)}
            </Text>
            <Badge size="xs" variant="light" color="gray">{t(`connections.kind.${connection.kind}`)}</Badge>
            {connection.id === agent.defaultConnection && <Badge size="xs" variant="light">{t("connections.isDefault")}</Badge>}
          </Group>
          {connection.kind === CONNECTION_KINDS.custom && (
            <Button size="compact-xs" variant="subtle" color="red" loading={change.busy} onClick={() => { change.run(() => removeConnection(agent.host, connection.id)); }}>
              {t("connections.remove")}
            </Button>
          )}
        </Group>
        <Text size="xs" c="dimmed">
          {connection.provider === null ? t("connections.providerUnknown") : t("connections.provider", { provider: connection.provider })}
          {connection.keyVariable !== null && ` · ${t("connections.keyVariable", { variable: connection.keyVariable })}`}
          {settings.length > 0 && ` · ${t("connections.settings", { names: settings.join(", ") })}`}
        </Text>
        {agent.installed && <KeyField agent={agent} connection={connection} keychainAvailable={keychainAvailable} focusKey={focusKey && connection.id === CONNECTION_IDS.apiKey} />}
        <Text size="xs" fw={600}>
          {t("models.of", { connection: connectionLabel(connection) })}
        </Text>
        {connection.models.length === 0 && (
          <Text size="sm" c="dimmed">
            {agent.installed && !agent.listsModels ? t("models.cannotList", { agent: agent.title }) : t("models.none")}
          </Text>
        )}
        {connection.models.map((model) => (
          <ModelRow key={model.id} agent={agent} connection={connection} model={model} />
        ))}
        <Group>
          <Button size="compact-xs" variant="light" onClick={() => { setAdding((open) => !open); }}>
            {t("models.add")}
          </Button>
        </Group>
        {adding && <ModelForm agent={agent} connection={connection} model={null} onDone={() => { setAdding(false); }} />}
        {change.failed !== null && <Failure cause={change.failed} />}
      </Stack>
    </Paper>
  );
};

/** Settings as `NAME=value` lines; a line without a name is left out. */
const settingsOf = (text: string): Record<string, string> =>
  Object.fromEntries(
    text
      .split("\n")
      .map((line) => line.trim())
      .filter((line) => line.includes("="))
      .map((line) => [line.slice(0, line.indexOf("=")).trim(), line.slice(line.indexOf("=") + 1).trim()] as const)
      .filter(([name]) => name !== ""),
  );

/** A connection of the person's own: another provider, another account, another endpoint. */
const ConnectionForm = ({ agent, onDone }: Readonly<{ agent: AgentInfo; onDone: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.agents);
  const change = useAgentChange();
  const [id, setId] = useState("");
  const [label, setLabel] = useState("");
  const [provider, setProvider] = useState("");
  const [keyVariable, setKeyVariable] = useState("");
  const [settings, setSettings] = useState("");
  const save = () => {
    change.run(
      () =>
        saveConnection(agent.host, id.trim(), {
          ...(label.trim() === "" ? {} : { label: label.trim() }),
          ...(provider.trim() === "" ? {} : { provider: provider.trim() }),
          ...(keyVariable.trim() === "" ? {} : { keyVariable: keyVariable.trim() }),
          environment: settingsOf(settings),
        }),
      onDone,
    );
  };
  return (
    <Stack gap="xs">
      <TextInput label={t("connections.id")} description={t("connections.idHint")} value={id} onChange={(event) => { setId(event.currentTarget.value); }} dir="ltr" data-autofocus />
      <TextInput label={t("connections.label")} value={label} onChange={(event) => { setLabel(event.currentTarget.value); }} />
      <TextInput label={t("connections.providerLabel")} value={provider} onChange={(event) => { setProvider(event.currentTarget.value); }} />
      <TextInput label={t("connections.keyVariableLabel")} description={t("connections.keyVariableHint")} value={keyVariable} onChange={(event) => { setKeyVariable(event.currentTarget.value); }} dir="ltr" />
      <Textarea label={t("connections.settingsLabel")} description={t("connections.settingsHint")} value={settings} onChange={(event) => { setSettings(event.currentTarget.value); }} autosize minRows={2} dir="ltr" />
      <Group justify="flex-end">
        <Button size="xs" loading={change.busy} disabled={id.trim() === ""} onClick={save}>
          {t("connections.save")}
        </Button>
      </Group>
      {change.failed !== null && <Failure cause={change.failed} />}
    </Stack>
  );
};

/** The agent's connections, the one a launch that names none runs on, and a form for another. */
const ConnectionsSection = ({ agent, keychainAvailable, focusKey }: Readonly<{ agent: AgentInfo; keychainAvailable: boolean; focusKey: boolean }>) => {
  const { t } = useTranslation(NAMESPACES.agents);
  const change = useAgentChange();
  const [adding, setAdding] = useState(false);
  return (
    <Stack gap="sm">
      <Select
        label={t("connections.default")}
        description={t("connections.defaultHint")}
        data={agent.connections.filter((connection) => isSetUp(connection) || connection.id === agent.defaultConnection).map((connection) => ({ value: connection.id, label: connectionLabel(connection) }))}
        value={agent.defaultConnection}
        onChange={(value) => { if (value !== null && value !== agent.defaultConnection) change.run(() => setDefaultConnection(agent.host, value)); }}
        allowDeselect={false}
        disabled={change.busy}
      />
      {change.failed !== null && <Failure cause={change.failed} />}
      {agent.connections.map((connection) => (
        <ConnectionCard key={connection.id} agent={agent} connection={connection} keychainAvailable={keychainAvailable} focusKey={focusKey} />
      ))}
      <Group>
        <Button size="xs" variant="light" onClick={() => { setAdding((open) => !open); }}>
          {t("connections.add")}
        </Button>
      </Group>
      {adding && (
        <Section title={t("connections.addTitle")}>
          <ConnectionForm agent={agent} onDone={() => { setAdding(false); }} />
        </Section>
      )}
    </Stack>
  );
};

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
      {plugin.detail !== null && <Text size="sm" c="dimmed" dir="ltr">{plugin.detail}</Text>}
      {plugin.verify !== null && <Text size="sm" c="dimmed">{plugin.verify}</Text>}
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
      {OFFERS.map((offer) => (
        <Stack key={offer} gap={2}>
          <Fact label={t(`offers.${offer}`)}>
            <Badge variant="light" color={agent.capabilities[offer] ? "teal" : "gray"}>{agent.capabilities[offer] ? t("offers.yes") : t("offers.no")}</Badge>
          </Fact>
          {!agent.capabilities[offer] && <Text size="xs" c="dimmed">{t(`offers.why.${offer}`, { agent: agent.title })}</Text>}
        </Stack>
      ))}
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
const AgentDrawer = ({ entry, keychainAvailable, focusKey, onClose }: Readonly<{ entry: AgentEntry | null; keychainAvailable: boolean; focusKey: boolean; onClose: () => void }>) => {
  const title = useAgentTitle();
  if (entry === null) return <Drawer opened={false} onClose={onClose} />;
  const { query } = entry;
  return (
    <Drawer opened onClose={onClose} position="right" size="lg" title={title(entry.host)}>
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

/** How many models the agent's default connection has; an installed agent with none uses its own default. */
const modelsText = (t: AgentsT, agent: AgentInfo): string =>
  agent.models.length === 0 && agent.installed ? t("models.ownDefault") : t("models.count", { count: agent.models.length });

/** One agent's card: its name and Nightshift in it, whether it is installed, how it is connected and its models. */
const AgentCard = ({ entry }: Readonly<{ entry: AgentEntry }>) => {
  const { t } = useTranslation(NAMESPACES.agents);
  const title = useAgentTitle();
  return (
    <Stack gap="xs" data-testid="agent-card">
      <Group justify="space-between" wrap="nowrap">
        <Group gap={8} wrap="nowrap">
          <IconRobot size={18} color="var(--mantine-primary-color-filled)" />
          <CardTitle fw={600}>{title(entry.host)}</CardTitle>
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
const agentColumns = (t: AgentsT, title: (host: string) => string): ColumnInput<AgentEntry>[] => [
  { key: "host", header: t("columns.agent"), sortable: true, accessor: (entry) => title(entry.host) },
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
        <Autocomplete style={{ flex: 1 }} label={t("scheduleDefault.title")} description={t("scheduleDefault.hint")} data={choices.map((choice) => choice.value)} value={seat} onChange={setSeat} dir="ltr" />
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
  const { overview, entries, agents: list } = useAgents();
  const store = useStoreAgent();
  const title = useAgentTitle();
  const [openHost, setOpenHost] = useState<string | null>(null);
  const [focusKey, setFocusKey] = useState(false);
  const hosts = entries.map((entry) => entry.host);
  const keyHosts = list.filter((agent) => agent.installed && agent.takesApiKey).map((agent) => agent.host);
  const savedKeyHosts = list.filter((agent) => agent.connection === CONNECTIONS.apiKey).map((agent) => agent.host);
  const installHosts = list.filter((agent) => agent.installed && agent.plugin.installable && !(agent.plugin.installed && agent.plugin.compatible)).map((agent) => agent.host);
  const hostEnum = (values: readonly string[]) => (values.length === 0 ? [""] : [...values]);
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
          properties: { host: { type: "string", enum: hostEnum(hosts), description: "The agent." } },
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
          properties: { host: { type: "string", enum: hostEnum(keyHosts), description: "The agent that should take the key." } },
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
          properties: { host: { type: "string", enum: hostEnum(savedKeyHosts), description: "The agent." } },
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
          properties: { host: { type: "string", enum: hostEnum(installHosts), description: "The agent." } },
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
      {overview.data !== undefined && <ScheduleDefault overview={overview.data} />}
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
