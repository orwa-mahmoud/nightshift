import type { AgentConnection, AgentInfo, AgentModel } from "@contracts/agents";
import type { ModelPreferences, ModelPreferencesPatch, ModelRole } from "@contracts/settings";
import { MODEL_ROLES, modelConnectionKey } from "@contracts/settings";
import { NAMESPACES } from "@core/constants";
import { toggled } from "@core/lists";
import { ActionIcon, Anchor, Button, Group, Paper, Select, Stack, Switch, Text, TextInput, UnstyledButton } from "@mantine/core";
import { isUnreported, MODEL_STANDINGS, type ModelStanding, moved, ordered, type PickContext, standingOf } from "@shared/agents/model-choices";
import { familiesOf } from "@shared/agents/model-families";
import { AGENTS_PAGE_PATHS } from "@shared/agents/paths";
import { isSetUp, modelLabel, useAgents, useAgentTitle, useConnectionName } from "@shared/agents/use-agents";
import { useProjects } from "@shared/projects/use-projects";
import { useModelPreferences, useUpdateSettings } from "@shared/settings/use-settings";
import { QueryState } from "@shared/ui/QueryState";
import { Section } from "@shared/ui/Section";
import { StateView } from "@shared/ui/StateView";
import { IconArrowDown, IconArrowUp, IconChevronDown, IconChevronRight, IconGripVertical } from "@tabler/icons-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";
import { useFound } from "./search";
import { SaveProblem } from "./SettingInputs";

const ICON = 14;
/** The least a model's name keeps beside its controls; on a narrower screen they go under it. */
const MODEL_NAME_ROOM = "1 1 10rem";
/** A list longer than this can be searched. */
const SEARCHED_FROM = 8;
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

/** A model with its place in the whole order. */
interface Listed {
  readonly model: AgentModel;
  readonly index: number;
}

/** One connection's models: dragged or stepped into order, each shown or hidden, offered or turned off. */
const ConnectionModels = ({ agent, connection, preferences, scope, save }: Readonly<ConnectionProps>) => {
  const { t } = useTranslation(NAMESPACES.settings);
  const { t: tAgents } = useTranslation(NAMESPACES.agents);
  const connectionName = useConnectionName();
  const key = modelConnectionKey(agent.host, connection.id);
  const context = contextOf(scope);
  const models = ordered(connection.models, preferences, key, context);
  const ids = models.map((model) => model.id);
  const [dragged, setDragged] = useState<string | null>(null);
  const [open, setOpen] = useState(false);
  const [search, setSearch] = useState("");
  const preset = connection.models.find((model) => model.default);
  const choices = preferences.connections[key] ?? { order: [], hidden: [], disabled: [] };
  const place = (id: string, to: number) => {
    const next = moved(ids, id, to);
    if (next.join("\n") !== ids.join("\n")) save(orderPatch(scope, key, next));
  };
  /** One model among `beside`, the ones it is listed with: a step goes past the next of those, whatever is listed apart. */
  const row = ({ model, index }: Listed, at: number, beside: readonly Listed[]) => {
    const name = modelLabel(model);
    const standing = standingOf(preferences, key, model.id);
    return (
      <Group
        key={model.id}
        gap="xs"
        justify="space-between"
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
        <Group gap="xs" wrap="nowrap" style={{ flex: MODEL_NAME_ROOM, minWidth: 0 }}>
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
            {isUnreported(agent, connection.models, model.id) && (
              <Text size="xs" c="orange" data-testid="model-unreported">
                {t("models.unreported", { agent: agent.title })}
              </Text>
            )}
          </Stack>
        </Group>
        <Group gap="xs" wrap="nowrap">
          <ActionIcon variant="subtle" color="gray" size="sm" disabled={at === 0} aria-label={t("models.up", { model: name })} onClick={() => { place(model.id, beside[at - 1]?.index ?? index); }}>
            <IconArrowUp size={ICON} />
          </ActionIcon>
          <ActionIcon variant="subtle" color="gray" size="sm" disabled={at === beside.length - 1} aria-label={t("models.down", { model: name })} onClick={() => { place(model.id, beside[at + 1]?.index ?? index); }}>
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
      </Group>
    );
  };
  const wanted = search.trim().toLocaleLowerCase();
  const listed = models.map((model, index) => ({ model, index })).filter(({ model }) => `${modelLabel(model)} ${model.id}`.toLocaleLowerCase().includes(wanted));
  const inUse = ({ model }: Listed): boolean => standingOf(preferences, key, model.id) === MODEL_STANDINGS.shown;
  const Chevron = open ? IconChevronDown : IconChevronRight;
  return (
    <Paper withBorder radius="md" p="sm" data-testid="model-connection" data-connection={key}>
      <Stack gap="xs">
        <Group justify="space-between" gap="xs" wrap="wrap">
          <UnstyledButton aria-expanded={open} onClick={() => { setOpen(!open); }}>
            <Group gap="xs" wrap="nowrap">
              <Chevron size={16} aria-hidden />
              <Text size="sm" fw={600}>
                {t("models.connection", { agent: agent.title, connection: connectionName(connection) })}
              </Text>
              <Text size="xs" c="dimmed">
                {[t("models.count", { count: familiesOf(models).length }), ...(preset === undefined ? [] : [t("models.preset", { model: modelLabel(preset) })])].join(" · ")}
              </Text>
            </Group>
          </UnstyledButton>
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
        {open && (
          <Stack gap="xs">
            {models.length > SEARCHED_FROM && <TextInput size="xs" aria-label={tAgents("models.search")} placeholder={tAgents("models.search")} value={search} onChange={(event) => { setSearch(event.currentTarget.value); }} />}
            {models.length === 0 && (
              <Text size="sm" c="dimmed">
                {t("models.none")}
              </Text>
            )}
            {/* The ones every picker lists come first, then the ones a person took off it. */}
            {listed.filter(inUse).map((each, at, beside) => row(each, at, beside))}
            {listed.some((each) => !inUse(each)) && (
              <Text size="xs" c="dimmed" mt="xs">
                {t("models.off")}
              </Text>
            )}
            {listed.filter((each) => !inUse(each)).map((each, at, beside) => row(each, at, beside))}
            {models.length > 0 && listed.length === 0 && (
              <Text size="sm" c="dimmed">
                {tAgents("models.notFound")}
              </Text>
            )}
          </Stack>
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
  const { t: tAgents } = useTranslation(NAMESPACES.agents);
  const preferences = useModelPreferences();
  const { overview, entries, agents } = useAgents();
  const agentTitle = useAgentTitle();
  const projects = useProjects();
  const update = useUpdateSettings();
  const [scopeValue, setScopeValue] = useState(ALL);
  const scope = scopeOf(scopeValue);
  const installed = agents.filter((agent) => agent.installed);
  /** Some agents have not answered yet, and the ones whose answer could not be read. */
  const isAsking = entries.some(({ query }) => query.isPending);
  const silent = entries.filter(({ query }) => query.isError && query.data === undefined);
  const scopes = [
    { value: ALL, label: t("models.scope.all") },
    ...Object.values(MODEL_ROLES).map((role) => ({ value: `${ROLE_PREFIX}${role}`, label: t(`models.scope.roles.${role}`) })),
    ...(projects.data?.projects ?? []).map((project) => ({ value: `${PROJECT_PREFIX}${project.id}`, label: t("models.scope.project", { name: project.name }) })),
  ];
  // An order kept for a role or a project names the connection's models as they stand; the general order is never touched by it.
  const save = (patch: ModelPreferencesPatch) => { update.mutate({ models: patch }); };
  const found = useFound(t("models.title"), t("models.intro"), ...installed.map((agent) => agent.title), ...installed.flatMap((agent) => agent.connections.flatMap((connection) => connection.models.map(modelLabel))));
  if (!found) return null;
  return (
    <Section>
      <Stack gap="sm" data-testid="models-section" data-setting>
        <Text size="sm" c="dimmed">
          {t("models.intro")}
        </Text>
        <Select label={t("models.scope.label")} data={scopes} value={scopeValue} onChange={(value) => { setScopeValue(value ?? ALL); }} allowDeselect={false} w={320} maw="100%" />
        <SaveProblem error={update.error} />
        {installed.flatMap((agent) =>
          agent.connections.filter(isSetUp).map((connection) => <ConnectionModels key={modelConnectionKey(agent.host, connection.id)} agent={agent} connection={connection} preferences={preferences} scope={scope} save={save} />),
        )}
        <QueryState isPending={overview.isPending || (installed.length === 0 && isAsking)} error={overview.error} hasData={overview.data !== undefined && !(installed.length === 0 && isAsking)} onRetry={() => void overview.refetch()}>
          {installed.length === 0 && silent.length === 0 && (
            <Text size="sm" c="dimmed">
              {t("models.noAgents")}{" "}
              <Anchor inherit component={Link} to={AGENTS_PAGE_PATHS.all}>
                {tAgents("seat.openAgents")}
              </Anchor>
            </Text>
          )}
          {silent.map(({ host, query }) => (
            <StateView key={host} state={{ kind: "failed", message: t("models.unread", { agent: agentTitle(host) }), onRetry: () => { void query.refetch(); } }} />
          ))}
        </QueryState>
      </Stack>
    </Section>
  );
};
