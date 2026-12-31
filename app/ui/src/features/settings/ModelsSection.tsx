import type { AgentConnection, AgentInfo, AgentModel } from "@contracts/agents";
import type { ModelPreferences } from "@contracts/settings";
import { MODEL_ROLES, modelConnectionKey } from "@contracts/settings";
import { NAMESPACES } from "@core/constants";
import { sameList, without } from "@core/lists";
import { ActionIcon, Anchor, Button, Divider, Group, Select, Stack, Switch, Text, UnstyledButton } from "@mantine/core";
import { isUnreported, MODEL_STANDINGS, type ModelStanding, moved, ordered, standingOf } from "@shared/agents/model-choices";
import { familiesOf } from "@shared/agents/model-families";
import { AGENTS_PAGE_PATHS } from "@shared/agents/paths";
import { isOffered, modelLabel, useAgents, useAgentTitle, useConnectionName } from "@shared/agents/use-agents";
import { useProjectNames } from "@shared/project-names";
import { useProjects } from "@shared/projects/use-projects";
import { type ModelPreferencesChange, useChangeModelPreferences, useModelPreferences } from "@shared/settings/use-settings";
import { QueryState } from "@shared/ui/QueryState";
import { FindField, isFound } from "@shared/ui/FindField";
import { OpenArrow } from "@shared/ui/reading-arrows";
import { Section } from "@shared/ui/Section";
import { ListRow } from "@shared/ui/listed";
import { StateView } from "@shared/ui/StateView";
import { IconArrowDown, IconArrowUp, IconGripVertical } from "@tabler/icons-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";
import { choicesOf, contextOf, orderPatch, type Scope } from "./model-scope";
import { useFound } from "./search";
import { SaveProblem } from "./SettingInputs";

const ICON = 14;
/** The least a model's name keeps beside its controls; on a narrower screen they go under it. */
const MODEL_NAME_ROOM = "1 1 10rem";
const ALL = "all";
const ROLE_PREFIX = "role:";
const PROJECT_PREFIX = "project:";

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

/** How much a model row stands out: faint while dragged, a little faint while hidden or turned off. */
const rowOpacity = (dragging: boolean, standing: ModelStanding): number => {
  if (dragging) return 0.5;
  return standing === MODEL_STANDINGS.shown ? 1 : 0.7;
};

interface ConnectionProps {
  readonly agent: AgentInfo;
  readonly connection: AgentConnection;
  readonly preferences: ModelPreferences;
  readonly scope: Scope;
  readonly save: (change: ModelPreferencesChange) => void;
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
  const choices = choicesOf(preferences, key);
  const place = (id: string, to: number) => {
    if (sameList(moved(ids, id, to), ids)) return;
    save((now) => orderPatch(scope, key, moved(ordered(connection.models, now, key, context).map((model) => model.id), id, to)));
  };
  const switchModels = (list: "hidden" | "disabled", ids: readonly string[], isOff: boolean) => {
    save((now) => ({ connections: { [key]: { [list]: [...without(choicesOf(now, key)[list], ids), ...(isOff ? ids : [])] } } }));
  };
  /** The two switches of the models `ids`: on when every one of them is. */
  const switches = (ids: readonly string[], names: { readonly show: string; readonly offer: string }) => (
    <>
      <Switch
        size="xs"
        label={t("models.shown")}
        aria-label={names.show}
        checked={!ids.some((id) => choices.hidden.includes(id))}
        onChange={(event) => { switchModels("hidden", ids, !event.currentTarget.checked); }}
      />
      <Switch
        size="xs"
        label={t("models.offered")}
        aria-label={names.offer}
        checked={!ids.some((id) => choices.disabled.includes(id))}
        onChange={(event) => { switchModels("disabled", ids, !event.currentTarget.checked); }}
      />
    </>
  );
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
          {switches([model.id], { show: t("models.showLabel", { model: name }), offer: t("models.offerLabel", { model: name }) })}
        </Group>
      </Group>
    );
  };
  const listed = models.map((model, index) => ({ model, index })).filter(({ model }) => isFound(search, [modelLabel(model), model.id]));
  const inUse = ({ model }: Listed): boolean => standingOf(preferences, key, model.id) === MODEL_STANDINGS.shown;
  const listedIds = listed.map(({ model }) => model.id);
  return (
    <ListRow testId="model-connection" gap="xs" data-connection={key}>
      <Group justify="space-between" gap="xs" wrap="wrap">
        <UnstyledButton aria-expanded={open} onClick={() => { setOpen(!open); }}>
          <Group gap="xs" wrap="nowrap">
            <OpenArrow open={open} size={16} />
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
              <Button size="compact-xs" variant="subtle" onClick={() => { save(() => orderPatch(scope, key, null)); }}>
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
          <FindField label={tAgents("models.search")} count={models.length} value={search} onChange={setSearch} />
          {models.length === 0 && (
            <Text size="sm" c="dimmed">
              {t("models.none")}
            </Text>
          )}
          {listed.length > 1 && (
            <>
              <Group gap="xs" justify="space-between" data-testid="models-all">
                <Text size="sm" fw={600} style={{ flex: MODEL_NAME_ROOM, minWidth: 0 }}>
                  {t(search.trim() === "" ? "models.all" : "models.allFound")}{" "}
                  <Text span size="xs" c="dimmed" fw={400}>
                    {t("models.on", { on: listed.filter(inUse).length, total: listed.length })}
                  </Text>
                </Text>
                <Group gap="xs" wrap="nowrap">
                  {switches(listedIds, { show: t("models.showAll"), offer: t("models.offerAll") })}
                </Group>
              </Group>
              <Divider />
            </>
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
    </ListRow>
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
  const projectNames = useProjectNames();
  const update = useChangeModelPreferences();
  const [scopeValue, setScopeValue] = useState(ALL);
  const scope = scopeOf(scopeValue);
  const installed = agents.filter((agent) => agent.installed);
  /** Some agents have not answered yet, and the ones whose answer could not be read. */
  const isAsking = entries.some(({ query }) => query.isPending);
  const silent = entries.filter(({ query }) => query.isError && query.data === undefined);
  const scopes = [
    { value: ALL, label: t("models.scope.all") },
    ...Object.values(MODEL_ROLES).map((role) => ({ value: `${ROLE_PREFIX}${role}`, label: t(`models.scope.roles.${role}`) })),
    ...(projects.data?.projects ?? []).map((project) => ({ value: `${PROJECT_PREFIX}${project.id}`, label: t("models.scope.project", { name: projectNames.get(project.id) ?? project.name }) })),
  ];
  // An order kept for a role or a project names the connection's models as they stand; the general order is never touched by it.
  const save = (change: ModelPreferencesChange) => { update.mutate(change); };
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
          agent.connections.filter(isOffered).map((connection) => <ConnectionModels key={modelConnectionKey(agent.host, connection.id)} agent={agent} connection={connection} preferences={preferences} scope={scope} save={save} />),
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
