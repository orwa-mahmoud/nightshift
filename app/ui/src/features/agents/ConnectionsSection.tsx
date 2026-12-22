import { ConfirmButton } from "@shared/ui/ConfirmButton";
import type { AgentConnection, AgentInfo, AgentModel } from "@contracts/agents";
import { CONNECTION_IDS, CONNECTION_KINDS, ORIGINS } from "@contracts/agents";
import { NAMESPACES } from "@core/constants";
import { shortNameOf } from "@core/short-name";
import { Badge, Button, Group, NumberInput, Paper, PasswordInput, Select, Stack, Text, Textarea, TextInput, UnstyledButton } from "@mantine/core";
import { familiesOf, type ModelFamily } from "@shared/agents/model-families";
import { isSetUp, modelLabel, useConnectionName } from "@shared/agents/use-agents";
import { useFormat } from "@shared/format";
import { IconChevronDown, IconChevronRight } from "@tabler/icons-react";
import { useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { removeConnection, removeKey, removeModel, saveConnection, saveKey, saveModel, setDefaultConnection } from "./api";
import { Failure, Section, useAgentChange } from "./parts";

/** A connection's key: saved in the keychain from this form, never shown again. */
const KeyField = ({ agent, connection, keychainAvailable, focusKey }: Readonly<{ agent: AgentInfo; connection: AgentConnection; keychainAvailable: boolean; focusKey: boolean }>) => {
  const { t } = useTranslation(NAMESPACES.agents);
  const change = useAgentChange();
  const connectionName = useConnectionName();
  const [key, setKey] = useState("");
  if (connection.keyVariable === null) return null;
  if (!keychainAvailable) return <Text size="sm" c="dimmed">{t("key.noKeychain")}</Text>;
  const name = connectionName(connection);
  return (
    <Stack gap="xs">
      {connection.hasKey === true ? (
        <Group justify="space-between" align="center">
          <Text size="sm">{connection.id === CONNECTION_IDS.apiKey ? t("key.saved", { agent: agent.title }) : t("connections.keySaved")}</Text>
          <ConfirmButton size="xs" variant="light" loading={change.busy} label={t("key.remove")} onConfirm={() => { change.run(() => removeKey(agent.host, connection.id)); }} />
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

/** A form opened inside the dialog starts at its first field, which also brings it into view. */
const startHere = (field: HTMLInputElement | null): void => { field?.focus(); };

const listOf = (text: string): string[] => text.split(",").map((part) => part.trim()).filter((part) => part !== "");

/** A model's own settings: the person's name for it, its window, what it can do and the effort levels it takes. */
const ModelForm = ({ agent, connection, model, onDone }: Readonly<{ agent: AgentInfo; connection: AgentConnection; model: AgentModel | null; onDone: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.agents);
  const { t: tCommon } = useTranslation(NAMESPACES.common);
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
      {model === null && <TextInput ref={startHere} label={t("models.id")} description={t("models.addHint", { agent: agent.title })} value={id} onChange={(event) => { setId(event.currentTarget.value); }} dir="ltr" />}
      <TextInput ref={model === null ? undefined : startHere} label={t("models.alias")} value={alias} onChange={(event) => { setAlias(event.currentTarget.value); }} />
      <NumberInput label={t("models.window")} min={1} value={window} onChange={setWindow} />
      <TextInput label={t("models.capabilities")} description={t("models.listHint")} value={capabilities} onChange={(event) => { setCapabilities(event.currentTarget.value); }} dir="ltr" />
      <TextInput label={t("models.efforts")} description={t("models.listHint")} value={efforts} onChange={(event) => { setEfforts(event.currentTarget.value); }} dir="ltr" />
      <Group justify="flex-end" gap="xs">
        <Button size="xs" variant="default" onClick={onDone}>
          {tCommon("actions.cancel")}
        </Button>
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
            <ConfirmButton size="compact-xs" variant="subtle" loading={change.busy} label={t("models.forget")} onConfirm={() => { change.run(() => removeModel(agent.host, connection.id, model.id)); }} />
          )}
        </Group>
      </Group>
      {editing && <ModelForm agent={agent} connection={connection} model={model} onDone={() => { setEditing(false); }} />}
      {change.failed !== null && <Failure cause={change.failed} />}
    </Stack>
  );
};

/** A model the agent lists under one id per effort: one line with its name, and each id's row when the person opens it. */
const FamilyRow = ({ agent, connection, family }: Readonly<{ agent: AgentInfo; connection: AgentConnection; family: ModelFamily }>) => {
  const { t } = useTranslation(NAMESPACES.agents);
  const [open, setOpen] = useState(false);
  return (
    <Stack gap={4} data-testid="agent-model-family">
      <Group justify="space-between" wrap="nowrap" gap="xs">
        <Group gap={6} wrap="nowrap" style={{ minWidth: 0 }}>
          <Text size="sm" fw={500} truncate>
            {family.label}
          </Text>
          <Badge size="xs" variant="light" color="gray" style={{ flex: "none" }}>
            {family.members.length}
          </Badge>
        </Group>
        <Button size="compact-xs" variant="subtle" style={{ flex: "none" }} aria-expanded={open} onClick={() => { setOpen((shown) => !shown); }}>
          {open ? t("models.hideIds") : t("models.showIds")}
        </Button>
      </Group>
      {open && (
        <Stack gap={4} ps="md">
          {family.members.map((model) => (
            <ModelRow key={model.id} agent={agent} connection={connection} model={model} />
          ))}
        </Stack>
      )}
    </Stack>
  );
};

/** A list longer than this opens on asking, and can be searched. */
const SHOWN_WHOLE = 8;

/** The models of one connection: all of a short list, or how many there are and the list on asking. */
const ModelList = ({ agent, connection }: Readonly<{ agent: AgentInfo; connection: AgentConnection }>) => {
  const { t } = useTranslation(NAMESPACES.agents);
  const [open, setOpen] = useState(false);
  const [search, setSearch] = useState("");
  const families = useMemo(() => familiesOf(connection.models), [connection.models]);
  if (families.length === 0) {
    return (
      <Text size="sm" c="dimmed">
        {agent.installed && !agent.listsModels ? t("models.cannotList", { agent: agent.title }) : t("models.none")}
      </Text>
    );
  }
  const long = families.length > SHOWN_WHOLE;
  const wanted = search.trim().toLocaleLowerCase();
  const found = families.filter((family) => [family.label, ...family.members.flatMap((model) => [modelLabel(model), model.id])].join(" ").toLocaleLowerCase().includes(wanted));
  const Chevron = open ? IconChevronDown : IconChevronRight;
  const count = t("models.count", { count: families.length });
  return (
    <>
      {long ? (
        <UnstyledButton aria-expanded={open} onClick={() => { setOpen(!open); }} data-testid="agent-models-open">
          <Group gap={6} wrap="nowrap">
            <Chevron size={16} aria-hidden />
            <Text size="sm" fw={500}>
              {count}
            </Text>
          </Group>
        </UnstyledButton>
      ) : (
        <Text size="sm" fw={500}>
          {count}
        </Text>
      )}
      {long && open && <TextInput size="xs" aria-label={t("models.search")} placeholder={t("models.search")} value={search} onChange={(event) => { setSearch(event.currentTarget.value); }} />}
      {(open || !long) &&
        found.map((family) =>
          family.members.length === 1 && family.members[0] !== undefined ? (
            <ModelRow key={family.id} agent={agent} connection={connection} model={family.members[0]} />
          ) : (
            <FamilyRow key={family.id} agent={agent} connection={connection} family={family} />
          ),
        )}
      {long && open && found.length === 0 && (
        <Text size="sm" c="dimmed">
          {t("models.notFound")}
        </Text>
      )}
    </>
  );
};

/** One connection: how it reaches its provider, its key, and its models. */
const ConnectionCard = ({ agent, connection, isDefault, keychainAvailable, focusKey }: Readonly<{ agent: AgentInfo; connection: AgentConnection; isDefault: boolean; keychainAvailable: boolean; focusKey: boolean }>) => {
  const { t } = useTranslation(NAMESPACES.agents);
  const change = useAgentChange();
  const connectionName = useConnectionName();
  const [adding, setAdding] = useState(false);
  const settings = Object.keys(connection.environment);
  return (
    <Paper withBorder p="sm" radius="md" data-testid="agent-connection-card">
      <Stack gap="xs">
        <Group justify="space-between" wrap="nowrap">
          <Group gap={6} wrap="wrap">
            <Text fw={600} size="sm">
              {connectionName(connection)}
            </Text>
            {(connection.label !== null || connection.kind === CONNECTION_KINDS.custom) && <Badge size="xs" variant="light" color="gray">{t(`connections.kind.${connection.kind}`)}</Badge>}
            {isDefault && <Badge size="xs" variant="light">{t("connections.isDefault")}</Badge>}
          </Group>
          {connection.kind === CONNECTION_KINDS.custom && (
            <ConfirmButton size="compact-xs" variant="subtle" loading={change.busy} label={t("connections.remove")} onConfirm={() => { change.run(() => removeConnection(agent.host, connection.id)); }} />
          )}
        </Group>
        <Text size="xs" c="dimmed">
          {connection.provider === null ? t("connections.providerUnknown") : t("connections.provider", { provider: connection.provider })}
          {connection.keyVariable !== null && ` · ${t("connections.keyVariable", { variable: connection.keyVariable })}`}
          {settings.length > 0 && ` · ${t("connections.settings", { names: settings.join(", ") })}`}
        </Text>
        {agent.installed && <KeyField agent={agent} connection={connection} keychainAvailable={keychainAvailable} focusKey={focusKey && connection.id === CONNECTION_IDS.apiKey} />}
        <ModelList agent={agent} connection={connection} />
        {adding ? (
          <ModelForm agent={agent} connection={connection} model={null} onDone={() => { setAdding(false); }} />
        ) : (
          <Group>
            <Button size="compact-xs" variant="light" onClick={() => { setAdding(true); }}>
              {t("models.add")}
            </Button>
          </Group>
        )}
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
  const { t: tCommon } = useTranslation(NAMESPACES.common);
  const change = useAgentChange();
  const [id, setId] = useState("");
  /** The short name follows the name until the person writes one. */
  const [named, setNamed] = useState(false);
  const [label, setLabel] = useState("");
  const [provider, setProvider] = useState("");
  const [keyVariable, setKeyVariable] = useState("");
  const [settings, setSettings] = useState("");
  /** Saving under a name in use would write over that connection. */
  const taken = agent.connections.some((connection) => connection.id === id.trim());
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
      <TextInput
        ref={startHere}
        label={t("connections.label")}
        value={label}
        onChange={(event) => {
          setLabel(event.currentTarget.value);
          if (!named) setId(shortNameOf(event.currentTarget.value));
        }}
      />
      <TextInput
        label={t("connections.id")}
        description={t("connections.idHint")}
        error={taken ? t("connections.idTaken") : undefined}
        value={id}
        onChange={(event) => {
          setNamed(true);
          setId(event.currentTarget.value);
        }}
        dir="ltr"
      />
      <TextInput label={t("connections.providerLabel")} value={provider} onChange={(event) => { setProvider(event.currentTarget.value); }} />
      <TextInput label={t("connections.keyVariableLabel")} description={t("connections.keyVariableHint")} value={keyVariable} onChange={(event) => { setKeyVariable(event.currentTarget.value); }} dir="ltr" />
      <Textarea label={t("connections.settingsLabel")} description={t("connections.settingsHint")} value={settings} onChange={(event) => { setSettings(event.currentTarget.value); }} autosize minRows={2} dir="ltr" />
      <Group justify="flex-end" gap="xs">
        <Button size="xs" variant="default" onClick={onDone}>
          {tCommon("actions.cancel")}
        </Button>
        <Button size="xs" loading={change.busy} disabled={id.trim() === "" || taken} onClick={save}>
          {t("connections.save")}
        </Button>
      </Group>
      {change.failed !== null && <Failure cause={change.failed} />}
    </Stack>
  );
};

/** The agent's connections, the one a launch that names none runs on, and a form for another. */
export const ConnectionsSection = ({ agent, keychainAvailable, focusKey }: Readonly<{ agent: AgentInfo; keychainAvailable: boolean; focusKey: boolean }>) => {
  const { t } = useTranslation(NAMESPACES.agents);
  const change = useAgentChange();
  const connectionName = useConnectionName();
  const [adding, setAdding] = useState(false);
  const usable = agent.connections.filter((connection) => isSetUp(connection) || connection.id === agent.defaultConnection);
  /** With one connection there is nothing to choose between, so none is called the default. */
  const several = usable.length > 1;
  return (
    <Stack gap="sm">
      {several && <Select
        label={t("connections.default")}
        description={t("connections.defaultHint")}
        data={usable.map((connection) => ({ value: connection.id, label: connectionName(connection) }))}
        value={agent.defaultConnection}
        onChange={(value) => { if (value !== null && value !== agent.defaultConnection) change.run(() => setDefaultConnection(agent.host, value)); }}
        allowDeselect={false}
        disabled={change.busy}
      />}
      {change.failed !== null && <Failure cause={change.failed} />}
      {agent.connections.map((connection) => (
        <ConnectionCard key={connection.id} agent={agent} connection={connection} isDefault={several && connection.id === agent.defaultConnection} keychainAvailable={keychainAvailable} focusKey={focusKey} />
      ))}
      {adding ? (
        <Section title={t("connections.addTitle")}>
          <ConnectionForm agent={agent} onDone={() => { setAdding(false); }} />
        </Section>
      ) : (
        <Group>
          <Button size="xs" variant="light" onClick={() => { setAdding(true); }}>
            {t("connections.add")}
          </Button>
        </Group>
      )}
    </Stack>
  );
};
