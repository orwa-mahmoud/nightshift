import type { AgentConnection, AgentInfo, AgentModel } from "@contracts/agents";
import type { ModelPreferences, ModelPreferencesPatch, ModelRole } from "@contracts/settings";
import { MODEL_ROLES, modelConnectionKey } from "@contracts/settings";
import { NAMESPACES } from "@core/constants";
import { ActionIcon, Badge, Button, Group, Paper, Select, Stack, Switch, Text } from "@mantine/core";
import { isUnreported, MODEL_STANDINGS, type ModelStanding, moved, ordered, type PickContext, standingOf, toggled } from "@shared/agents/model-choices";
import { isSetUp, modelLabel, useAgents, useConnectionName } from "@shared/agents/use-agents";
import { useProjects } from "@shared/projects/use-projects";
import { useModelPreferences, useUpdateSettings } from "@shared/settings/use-settings";
import { Section } from "@shared/ui/Section";
import { IconArrowDown, IconArrowUp, IconGripVertical } from "@tabler/icons-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";

const ICON = 14;
const ALL = "all";
const ROLE_PREFIX = "role:";
const PROJECT_PREFIX = "project:";

/** Whose order the list shows and changes: every picker's, one role's, or one project's. */
type Scope = { readonly kind: "all" } | { readonly kind: "role"; readonly role: ModelRole } | { readonly kind: "project"; readonly projectId: string };

const scopeOf = (value: string): Scope => {
  if (value.startsWith(ROLE_PREFIX)) {
    const role = Object.values(MODEL_ROLES).find((candidate) => candidate === value.slice(ROLE_PREFIX.length));
    if (role !== undefined) return { kind: "role", role };
  }
  if (value.startsWith(PROJECT_PREFIX)) return { kind: "project", projectId: value.slice(PROJECT_PREFIX.length) };
  return { kind: "all" };
};

/** Whether the scope keeps an order of its own for the connection, apart from every picker's. */
const hasOwnOrder = (preferences: ModelPreferences, scope: Scope, key: string): boolean => {
  if (scope.kind === "role") return preferences.roles[scope.role]?.[key] !== undefined;
  if (scope.kind === "project") return preferences.projects[scope.projectId]?.[key] !== undefined;
  return false;
};

/** The picker a scope orders models for: one role's, one project's, or every picker's. */
const contextOf = (scope: Scope): PickContext => {
  if (scope.kind === "role") return { role: scope.role };
  if (scope.kind === "project") return { projectId: scope.projectId };
  return {};
};

/** How much a model row stands out: faint while dragged, a little faint while hidden or turned off. */
const rowOpacity = (dragging: boolean, standing: ModelStanding): number => {
  if (dragging) return 0.5;
  return standing === MODEL_STANDINGS.shown ? 1 : 0.7;
};

/** The change that sets, or with null forgets, a connection's order in one scope. */
const orderPatch = (scope: Scope, key: string, order: readonly string[] | null): ModelPreferencesPatch => {
  if (scope.kind === "role") return { roles: { [scope.role]: { [key]: order } } };
  if (scope.kind === "project") return { projects: { [scope.projectId]: { [key]: order } } };
  return { connections: { [key]: { order: order ?? [] } } };
};

interface ConnectionProps {
  readonly agent: AgentInfo;
  readonly connection: AgentConnection;
  readonly preferences: ModelPreferences;
  readonly scope: Scope;
  readonly save: (patch: ModelPreferencesPatch) => void;
}

/** One connection's models: dragged or stepped into order, each shown or hidden, offered or turned off. */
const ConnectionModels = ({ agent, connection, preferences, scope, save }: Readonly<ConnectionProps>) => {
  const { t } = useTranslation(NAMESPACES.settings);
  const connectionName = useConnectionName();
  const key = modelConnectionKey(agent.host, connection.id);
  const context = contextOf(scope);
  const models = ordered(connection.models, preferences, key, context);
  const ids = models.map((model) => model.id);
  const [dragged, setDragged] = useState<string | null>(null);
  const choices = preferences.connections[key] ?? { order: [], hidden: [], disabled: [] };
  const place = (id: string, to: number) => {
    const next = moved(ids, id, to);
    if (next.join("\n") !== ids.join("\n")) save(orderPatch(scope, key, next));
  };
  const row = (model: AgentModel, index: number) => {
    const name = modelLabel(model);
    const standing = standingOf(preferences, key, model.id);
    return (
      <Group
        key={model.id}
        gap="xs"
        wrap="nowrap"
        draggable
        onDragStart={(event) => {
          setDragged(model.id);
          event.dataTransfer.effectAllowed = "move";
          event.dataTransfer.setData("text/plain", model.id);
        }}
        onDragEnd={() => { setDragged(null); }}
        onDragOver={(event) => { if (dragged !== null) event.preventDefault(); }}
        onDrop={(event) => {
          event.preventDefault();
          if (dragged !== null && dragged !== model.id) place(dragged, index);
          setDragged(null);
        }}
        style={{ opacity: rowOpacity(dragged === model.id, standing) }}
        data-testid="model-row"
        data-model={model.id}
        data-standing={standing}
      >
        <IconGripVertical size={ICON} aria-label={t("models.drag", { model: name })} style={{ cursor: "grab", flex: "none" }} />
        <Stack gap={0} style={{ flex: 1, minWidth: 0 }}>
          <Text size="sm" truncate>
            {name}
          </Text>
          {model.alias !== null && (
            <Text size="xs" c="dimmed" dir="ltr" truncate>
              {model.id}
            </Text>
          )}
        </Stack>
        {isUnreported(agent, connection.models, model.id) && (
          <Badge size="xs" variant="outline" color="orange" style={{ flex: "none" }} data-testid="model-unreported">
            {t("models.unreported", { agent: agent.title })}
          </Badge>
        )}
        <ActionIcon variant="subtle" color="gray" size="sm" disabled={index === 0} aria-label={t("models.up", { model: name })} onClick={() => { place(model.id, index - 1); }}>
          <IconArrowUp size={ICON} />
        </ActionIcon>
        <ActionIcon variant="subtle" color="gray" size="sm" disabled={index === ids.length - 1} aria-label={t("models.down", { model: name })} onClick={() => { place(model.id, index + 1); }}>
          <IconArrowDown size={ICON} />
        </ActionIcon>
        <Switch
          size="xs"
          label={t("models.shown")}
          aria-label={t("models.showLabel", { model: name })}
          checked={!choices.hidden.includes(model.id)}
          onChange={(event) => { save({ connections: { [key]: { hidden: toggled(choices.hidden, model.id, !event.currentTarget.checked) } } }); }}
        />
        <Switch
          size="xs"
          label={t("models.offered")}
          aria-label={t("models.offerLabel", { model: name })}
          checked={!choices.disabled.includes(model.id)}
          onChange={(event) => { save({ connections: { [key]: { disabled: toggled(choices.disabled, model.id, !event.currentTarget.checked) } } }); }}
        />
      </Group>
    );
  };
  return (
    <Paper withBorder radius="md" p="sm" data-testid="model-connection" data-connection={key}>
      <Stack gap="xs">
        <Group justify="space-between" gap="xs" wrap="wrap">
          <Text size="sm" fw={600}>
            {t("models.connection", { agent: agent.title, connection: connectionName(connection) })}
          </Text>
          {scope.kind !== "all" &&
            (hasOwnOrder(preferences, scope, key) ? (
              <Group gap="xs">
                <Text size="xs" c="dimmed">
                  {t("models.scope.own")}
                </Text>
                <Button size="compact-xs" variant="subtle" onClick={() => { save(orderPatch(scope, key, null)); }}>
                  {t("models.scope.forget")}
                </Button>
              </Group>
            ) : (
              <Text size="xs" c="dimmed">
                {t("models.scope.general")}
              </Text>
            ))}
        </Group>
        {models.length === 0 ? (
          <Text size="sm" c="dimmed">
            {t("models.none")}
          </Text>
        ) : (
          models.map((model, index) => row(model, index))
        )}
      </Stack>
    </Paper>
  );
};

/**
 * Every model under its agent and connection: the order every picker lists them in, a different
 * order for one role or one project, and which are hidden or turned off. Both stay listed, to
 * turn back on.
 */
export const ModelsSection = () => {
  const { t } = useTranslation(NAMESPACES.settings);
  const preferences = useModelPreferences();
  const { agents } = useAgents();
  const projects = useProjects();
  const update = useUpdateSettings();
  const [scopeValue, setScopeValue] = useState(ALL);
  const scope = scopeOf(scopeValue);
  const installed = agents.filter((agent) => agent.installed);
  const scopes = [
    { value: ALL, label: t("models.scope.all") },
    ...Object.values(MODEL_ROLES).map((role) => ({ value: `${ROLE_PREFIX}${role}`, label: t(`models.scope.roles.${role}`) })),
    ...(projects.data?.projects ?? []).map((project) => ({ value: `${PROJECT_PREFIX}${project.id}`, label: t("models.scope.project", { name: project.name }) })),
  ];
  // An order kept for a role or a project names the connection's models as they stand; the general order is never touched by it.
  const save = (patch: ModelPreferencesPatch) => { update.mutate({ models: patch }); };
  return (
    <Section title={t("models.title")}>
      <Stack gap="sm" data-testid="models-section">
        <Text size="sm" c="dimmed">
          {t("models.intro")}
        </Text>
        <Select label={t("models.scope.label")} data={scopes} value={scopeValue} onChange={(value) => { setScopeValue(value ?? ALL); }} allowDeselect={false} w={320} maw="100%" />
        {update.isError && (
          <Text size="xs" c="red" role="alert">
            {t("models.failed")}
          </Text>
        )}
        {installed.length === 0 ? (
          <Text size="sm" c="dimmed">
            {t("models.noAgents")}
          </Text>
        ) : (
          installed.flatMap((agent) =>
            agent.connections.filter(isSetUp).map((connection) => <ConnectionModels key={modelConnectionKey(agent.host, connection.id)} agent={agent} connection={connection} preferences={preferences} scope={scope} save={save} />),
          )
        )}
      </Stack>
    </Section>
  );
};
