import { useOpenerFocus } from "@shared/hooks/use-return-focus";
import { ConfirmButton } from "@shared/ui/ConfirmButton";
import type { AgentConnection, AgentInfo, AgentModel } from "@contracts/agents";
import { CONNECTION_KINDS, ORIGINS } from "@contracts/agents";
import { NAMESPACES } from "@core/constants";
import { Badge, Button, Group, Select, Stack, Text, UnstyledButton } from "@mantine/core";
import { familiesOf, type ModelFamily } from "@shared/agents/model-families";
import { isAdded, isOffered, modelLabel, useConnectionName } from "@shared/agents/use-agents";
import { useFormat } from "@shared/format";
import { FindField, isFound } from "@shared/ui/FindField";
import { OpenArrow } from "@shared/ui/reading-arrows";
import { useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { removeConnection, removeModel, setDefaultConnection } from "./api";
import { AccountForm } from "./AccountForm";
import { ConnectionForm } from "./ConnectionForm";
import { ModelForm } from "./ModelForm";
import { isWritten } from "./model-rules";
import { Failure, useAgentChange } from "./parts";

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

interface Props {
  readonly agent: AgentInfo;
  readonly connection: AgentConnection;
  readonly keychainAvailable: boolean;
  /** The page's address asks for this connection's form. */
  readonly isEditAsked: boolean;
  readonly onEditOpen: () => void;
  /** The connection was taken off, so its window has nothing left to show. */
  readonly onRemoved: () => void;
}

/** One connection: what its agent runs on by default, how it reaches its provider, its name and key, and the way to add a model above the models it has. */
export const ConnectionSection = ({ agent, connection, keychainAvailable, isEditAsked, onEditOpen, onRemoved }: Readonly<Props>) => {
  const { t } = useTranslation(NAMESPACES.agents);
  const format = useFormat();
  const change = useAgentChange();
  const connectionName = useConnectionName();
  const [adding, setAdding] = useState(false);
  const isAccount = connection.account !== null;
  const isSubscription = connection.kind === CONNECTION_KINDS.signIn && !isAccount;
  const [editing, setEditing] = useAskedForm(isEditAsked && !isSubscription, onEditOpen);
  const addButton = useOpenerFocus(adding);
  const editButton = useOpenerFocus(editing);
  const name = connectionName(connection);
  const plainly = isSubscription ? "connections.removeSignInBody" : "connections.removeBody";
  const removing = isAccount ? "account.removeBody" : plainly;
  const settings = Object.keys(connection.environment);
  const usable = agent.connections.filter((each) => (isAdded(each) && isOffered(each)) || each.id === agent.defaultConnection);
  return (
    <Stack gap="xs" data-testid="agent-connection-card">
      {/* With one connection there is nothing to choose between. */}
      {usable.length > 1 && <Select
        label={t("connections.default")}
        description={t("connections.defaultHint")}
        data={usable.map((each) => ({ value: each.id, label: connectionName(each) }))}
        value={agent.defaultConnection}
        onChange={(value) => { if (value !== null && value !== agent.defaultConnection) change.run(() => setDefaultConnection(agent.host, value)); }}
        allowDeselect={false}
        disabled={change.busy}
      />}
      <Group justify="space-between" wrap="nowrap" align="flex-start">
        <Text size="xs" c="dimmed">
          {connection.provider === null ? t("connections.providerUnknown") : t("connections.provider", { provider: connection.provider })}
          {connection.keyVariable !== null && ` · ${t("connections.keyVariable", { variable: connection.keyVariable })}`}
          {settings.length > 0 && ` · ${t("connections.settings", { names: format.names(settings) })}`}
        </Text>
        {isAdded(connection) && (
          <Group gap={4} wrap="nowrap" style={{ flex: "none" }}>
            {!isSubscription && (
              <Button ref={editButton} size="compact-xs" variant="subtle" aria-label={t("connections.editOne", { connection: name })} aria-expanded={editing} onClick={() => { setEditing((open) => !open); }}>
                {t("models.edit")}
              </Button>
            )}
            <ConfirmButton
              size="compact-xs"
              variant="subtle"
              loading={change.busy}
              label={t("connections.remove")}
              body={t(removing, { connection: name, agent: agent.title })}
              onConfirm={() => { change.run(() => removeConnection(agent.host, connection.id), onRemoved); }}
            />
          </Group>
        )}
      </Group>
      {editing && isAccount && <AccountForm agent={agent} connection={connection} onDone={() => { setEditing(false); }} />}
      {editing && !isAccount && <ConnectionForm agent={agent} connection={connection} keychainAvailable={keychainAvailable} onDone={() => { setEditing(false); }} />}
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
      <ModelList agent={agent} connection={connection} />
    </Stack>
  );
};
