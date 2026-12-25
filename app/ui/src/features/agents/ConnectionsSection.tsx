import { useOpenerFocus } from "@shared/hooks/use-return-focus";
import { ConfirmButton } from "@shared/ui/ConfirmButton";
import type { AgentConnection, AgentInfo, AgentModel } from "@contracts/agents";
import { CONNECTION_IDS, CONNECTION_KINDS, ORIGINS } from "@contracts/agents";
import { NAMESPACES } from "@core/constants";
import { Badge, Button, Group, Paper, PasswordInput, Select, Stack, Text, UnstyledButton } from "@mantine/core";
import { familiesOf, type ModelFamily } from "@shared/agents/model-families";
import { isSetUp, modelLabel, useConnectionName } from "@shared/agents/use-agents";
import { useFormat } from "@shared/format";
import { FindField, isFound } from "@shared/ui/FindField";
import { OpenArrow } from "@shared/ui/reading-arrows";
import { useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { removeConnection, removeKey, removeModel, saveKey, setDefaultConnection } from "./api";
import { ConnectionForm } from "./ConnectionForm";
import { ModelForm } from "./ModelForm";
import { isWritten } from "./model-rules";
import { Failure, Section, useAgentChange } from "./parts";
import { useTypedForm } from "./typed-forms";

/** A connection's key: saved in the keychain from this form, never shown again. */
const KeyField = ({ agent, connection, keychainAvailable, focusKey }: Readonly<{ agent: AgentInfo; connection: AgentConnection; keychainAvailable: boolean; focusKey: boolean }>) => {
  const { t } = useTranslation(NAMESPACES.agents);
  const change = useAgentChange();
  const connectionName = useConnectionName();
  const [key, setKey] = useState("");
  useTypedForm(key !== "");
  if (connection.keyVariable === null) return null;
  if (!keychainAvailable) return <Text size="sm" c="dimmed">{t("key.noKeychain")}</Text>;
  const name = connectionName(connection);
  const isAgentKey = connection.id === CONNECTION_IDS.apiKey;
  const save = () => { change.run(() => saveKey(agent.host, connection.id, key.trim()), () => { setKey(""); }); };
  return (
    <Stack gap="xs">
      {connection.hasKey === true ? (
        <Group justify="space-between" align="center">
          <Text size="sm">{isAgentKey ? t("key.saved", { agent: agent.title }) : t("connections.keySaved")}</Text>
          <ConfirmButton size="xs" variant="light" loading={change.busy} label={t("key.remove")} body={isAgentKey ? t("key.removeBody", { agent: agent.title }) : t("key.removeOwnBody", { connection: name })} onConfirm={() => { change.run(() => removeKey(agent.host, connection.id)); }} />
        </Group>
      ) : (
        <form onSubmit={(event) => { event.preventDefault(); if (key.trim() !== "") save(); }}>
          <Group align="flex-end" gap="xs">
            <PasswordInput
              style={{ flex: 1 }}
              label={isAgentKey ? t("key.label", { agent: agent.title }) : t("connections.keyLabel", { connection: name })}
              description={t("key.hint", { agent: agent.title })}
              value={key}
              onChange={(event) => { setKey(event.currentTarget.value); }}
              autoComplete="off"
              data-autofocus={focusKey ? true : undefined}
              dir="ltr"
            />
            <Button size="sm" type="submit" loading={change.busy} disabled={key.trim() === ""}>
              {t("key.save")}
            </Button>
          </Group>
        </form>
      )}
      {change.failed !== null && <Failure cause={change.failed} />}
    </Stack>
  );
};

/** Whether a form is open. One the page's address asks for opens once: `onOpen` then takes it out of the address, so the same request opens it again later. */
const useAskedForm = (isAsked: boolean, onOpen: () => void) => {
  const [open, setOpen] = useState(isAsked);
  useEffect(() => {
    if (!isAsked) return;
    setOpen(true);
    onOpen();
  }, [isAsked]);
  return [open, setOpen] as const;
};

/** One model of a connection: its id, what the person calls it, its window and where it came from. */
const ModelRow = ({ agent, connection, model }: Readonly<{ agent: AgentInfo; connection: AgentConnection; model: AgentModel }>) => {
  const { t } = useTranslation(NAMESPACES.agents);
  const format = useFormat();
  const change = useAgentChange();
  const [editing, setEditing] = useState(false);
  const editButton = useOpenerFocus(editing);
  const name = modelLabel(model);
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
          {model.capabilities.length > 0 && <Text size="xs" c="dimmed" dir="ltr">{model.capabilities.join(" · ")}</Text>}
          {model.efforts.length > 0 && <Text size="xs" c="dimmed" dir="ltr">{model.efforts.join(" · ")}</Text>}
        </Group>
        <Group gap={4} wrap="nowrap">
          <Button ref={editButton} size="compact-xs" variant="subtle" aria-label={t("models.editOne", { model: name })} aria-expanded={editing} onClick={() => { setEditing((open) => !open); }}>
            {t("models.edit")}
          </Button>
          {isWritten(model) && (
            <ConfirmButton
              size="compact-xs"
              variant="subtle"
              loading={change.busy}
              label={t("models.forget")}
              aria-label={t("models.forgetOne", { model: name })}
              body={t(model.origin === ORIGINS.configured ? "models.forgetAdded" : "models.forgetListed", { model: name, agent: agent.title })}
              onConfirm={() => { change.run(() => removeModel(agent.host, connection.id, model.id)); }}
            />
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

/** A list longer than this opens on asking. */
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
  const listed = open || !long;
  const found = families.filter((family) => isFound(search, [family.label, ...family.members.flatMap((model) => [modelLabel(model), model.id])]));
  const count = t("models.count", { count: families.length });
  return (
    <>
      {long ? (
        <UnstyledButton aria-expanded={open} onClick={() => { setOpen(!open); }} data-testid="agent-models-open">
          <Group gap={6} wrap="nowrap">
            <OpenArrow open={open} size={16} />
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
      {listed && <FindField label={t("models.search")} count={families.length} value={search} onChange={setSearch} />}
      {listed &&
        found.map((family) =>
          family.members.length === 1 && family.members[0] !== undefined ? (
            <ModelRow key={family.id} agent={agent} connection={connection} model={family.members[0]} />
          ) : (
            <FamilyRow key={family.id} agent={agent} connection={connection} family={family} />
          ),
        )}
      {listed && found.length === 0 && (
        <Text size="sm" c="dimmed">
          {t("models.notFound")}
        </Text>
      )}
    </>
  );
};

interface CardProps {
  readonly agent: AgentInfo;
  readonly connection: AgentConnection;
  readonly isDefault: boolean;
  readonly keychainAvailable: boolean;
  readonly focusKey: boolean;
  /** The page's address asks for this connection's form. */
  readonly isAsked: boolean;
  readonly onOpen: () => void;
}

/** One connection: how it reaches its provider, its key, and its models. */
const ConnectionCard = ({ agent, connection, isDefault, keychainAvailable, focusKey, isAsked, onOpen }: Readonly<CardProps>) => {
  const { t } = useTranslation(NAMESPACES.agents);
  const format = useFormat();
  const change = useAgentChange();
  const connectionName = useConnectionName();
  const [adding, setAdding] = useState(false);
  const [editing, setEditing] = useAskedForm(isAsked, onOpen);
  const addButton = useOpenerFocus(adding);
  const editButton = useOpenerFocus(editing);
  const name = connectionName(connection);
  const settings = Object.keys(connection.environment);
  return (
    <Paper withBorder p="sm" radius="md" data-testid="agent-connection-card">
      <Stack gap="xs">
        <Group justify="space-between" wrap="nowrap">
          <Group gap={6} wrap="wrap" style={{ minWidth: 0 }}>
            <Text fw={600} size="sm">
              {name}
            </Text>
            {(connection.label !== null || connection.kind === CONNECTION_KINDS.custom) && <Badge size="xs" variant="light" color="gray">{t(`connections.kind.${connection.kind}`)}</Badge>}
            {isDefault && <Badge size="xs" variant="light">{t("connections.isDefault")}</Badge>}
          </Group>
          {connection.kind === CONNECTION_KINDS.custom && (
            <Group gap={4} wrap="nowrap" style={{ flex: "none" }}>
              <Button ref={editButton} size="compact-xs" variant="subtle" aria-label={t("connections.editOne", { connection: name })} aria-expanded={editing} onClick={() => { setEditing((open) => !open); }}>
                {t("models.edit")}
              </Button>
              <ConfirmButton size="compact-xs" variant="subtle" loading={change.busy} label={t("connections.remove")} body={t("connections.removeBody", { connection: name })} onConfirm={() => { change.run(() => removeConnection(agent.host, connection.id)); }} />
            </Group>
          )}
        </Group>
        <Text size="xs" c="dimmed">
          {connection.provider === null ? t("connections.providerUnknown") : t("connections.provider", { provider: connection.provider })}
          {connection.keyVariable !== null && ` · ${t("connections.keyVariable", { variable: connection.keyVariable })}`}
          {settings.length > 0 && ` · ${t("connections.settings", { names: format.names(settings) })}`}
        </Text>
        {editing && <ConnectionForm agent={agent} connection={connection} onDone={() => { setEditing(false); }} />}
        {agent.installed && <KeyField agent={agent} connection={connection} keychainAvailable={keychainAvailable} focusKey={focusKey && connection.id === CONNECTION_IDS.apiKey} />}
        <ModelList agent={agent} connection={connection} />
        {adding ? (
          <ModelForm agent={agent} connection={connection} model={null} onDone={() => { setAdding(false); }} />
        ) : (
          <Group>
            <Button ref={addButton} size="compact-xs" variant="light" onClick={() => { setAdding(true); }}>
              {t("models.add")}
            </Button>
          </Group>
        )}
        {change.failed !== null && <Failure cause={change.failed} />}
      </Stack>
    </Paper>
  );
};

interface SectionProps {
  readonly agent: AgentInfo;
  readonly keychainAvailable: boolean;
  readonly focusKey: boolean;
  /** The connection of the person's own whose form the page's address asks for, empty for a new one; null asks for none. */
  readonly askedConnection: string | null;
  readonly onConnectionOpen: () => void;
}

/** The agent's connections, the one a launch that names none runs on, and a form for another. */
export const ConnectionsSection = ({ agent, keychainAvailable, focusKey, askedConnection, onConnectionOpen }: Readonly<SectionProps>) => {
  const { t } = useTranslation(NAMESPACES.agents);
  const change = useAgentChange();
  const connectionName = useConnectionName();
  const [adding, setAdding] = useAskedForm(askedConnection === "", onConnectionOpen);
  const addButton = useOpenerFocus(adding);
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
        <ConnectionCard
          key={connection.id}
          agent={agent}
          connection={connection}
          isDefault={several && connection.id === agent.defaultConnection}
          keychainAvailable={keychainAvailable}
          focusKey={focusKey}
          isAsked={connection.kind === CONNECTION_KINDS.custom && connection.id === askedConnection}
          onOpen={onConnectionOpen}
        />
      ))}
      {adding ? (
        <Section title={t("connections.addTitle")}>
          <ConnectionForm agent={agent} connection={null} onDone={() => { setAdding(false); }} />
        </Section>
      ) : (
        <Group>
          <Button ref={addButton} size="xs" variant="light" onClick={() => { setAdding(true); }}>
            {t("connections.add")}
          </Button>
        </Group>
      )}
    </Stack>
  );
};
