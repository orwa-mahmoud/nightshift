import { type AgentModel, EFFORT_SUPPORT } from "@contracts/agents";
import type { ChangeSessionRequest } from "@contracts/chat";
import { MODEL_ROLES, modelConnectionKey } from "@contracts/settings";
import { NAMESPACES } from "@core/constants";
import { Button, Group, Popover, Select, Stack, Text } from "@mantine/core";
import { connectionOf, modelChoiceLabel, useAgentTitle, useAgents } from "@shared/agents/use-agents";
import { ModelFlag } from "@shared/agents/ModelFlag";
import { pickable } from "@shared/agents/model-choices";
import { familiesOf, startingMember } from "@shared/agents/model-families";
import { useModelPreferences } from "@shared/settings/use-settings";
import { IconChevronDown } from "@tabler/icons-react";
import { useTranslation } from "react-i18next";
import { useSessions } from "@shared/chat/api";
import { RELEASES_FOCUS } from "@shared/ui/releases-focus";

const WIDTH = 280;
/** The lists open inside the popover, so choosing in one does not count as a click outside it. */
const INSIDE = { withinPortal: false } as const;

/** What a conversation runs on: its agent, the connection it reaches a provider through, its model and its effort. */
export interface ChatSeat {
  readonly host: string;
  readonly connection: string | null;
  readonly model: string | null;
  readonly effort: string | null;
}

/** What the model and effort pickers offer, and what picking in each changes. */
interface Choices {
  readonly models: { value: string; label: string }[];
  readonly model: string | null;
  readonly modelFor: (value: string | null) => string | null;
  readonly efforts: string[];
  readonly effort: string | null;
  readonly pickEffort: (value: string | null, onChange: (change: ChangeSessionRequest) => void) => void;
}

/** An agent that takes the effort on its own: each model as listed, and the efforts the chosen one takes. */
const nativeChoices = (models: readonly AgentModel[], seat: ChatSeat): Choices => {
  const takes = models.find((model) => model.id === seat.model)?.efforts ?? [];
  const efforts = [...new Set([...(takes.length > 0 ? takes : models.flatMap((model) => model.efforts)), ...(seat.effort === null ? [] : [seat.effort])])];
  return {
    models: models.map((model) => ({ value: model.id, label: modelChoiceLabel(model) })),
    model: seat.model,
    modelFor: (value) => value,
    efforts,
    effort: seat.effort,
    pickEffort: (value, onChange) => { if (value !== seat.effort) onChange({ effort: value }); },
  };
};

/**
 * An agent whose ids carry the effort, such as Cursor: one entry per model, and its efforts in the
 * effort picker. Picking either chooses the exact id the agent listed.
 */
const carriedChoices = (models: readonly AgentModel[], seat: ChatSeat): Choices => {
  const families = familiesOf(models);
  const family = families.find((each) => each.members.some((member) => member.id === seat.model));
  const chosen = family?.members.find((member) => member.id === seat.model);
  return {
    models: families.map((each) => ({ value: each.id, label: each.label })),
    model: family?.id ?? null,
    modelFor: (value) => {
      const picked = families.find((each) => each.id === value);
      return picked === undefined ? null : (startingMember(picked)?.id ?? null);
    },
    efforts: (family?.members ?? []).flatMap((member) => (member.carriedEffort === null ? [] : [member.carriedEffort])),
    effort: chosen?.carriedEffort ?? null,
    pickEffort: (value, onChange) => {
      if (family === undefined) return;
      const member = family.members.find((each) => each.carriedEffort === value) ?? startingMember(family);
      if (member !== undefined && member.id !== seat.model) onChange({ model: member.id });
    },
  };
};

/**
 * The agent, model and effort a conversation runs on; changing one moves the conversation, keeping
 * it. The connection is the one Settings names for the agent, and a model left empty is its
 * default. The effort is offered as the model takes it, and where an agent has no way to apply
 * one the picker says so instead. It is one small button that names all three and opens them.
 */
export const SeatPicker = ({ seat, projectId, onChange }: Readonly<{ seat: ChatSeat; projectId: string | null; onChange: (change: ChangeSessionRequest) => void }>) => {
  const { t } = useTranslation(NAMESPACES.chat);
  const sessions = useSessions();
  const { agents } = useAgents();
  const title = useAgentTitle();
  const hosts = sessions.data?.hosts ?? [];
  const usable = hosts.filter((candidate) => agents.find((agent) => agent.host === candidate)?.installed ?? true);
  const agent = agents.find((candidate) => candidate.host === seat.host);
  const connection = agent === undefined ? undefined : connectionOf(agent, seat.connection);
  const preferences = useModelPreferences();
  // The models in the person's order for conversations, without the ones hidden or turned off, save the one in use.
  const models = agent === undefined || connection === undefined ? [] : pickable(connection.models, preferences, modelConnectionKey(agent.host, connection.id), { role: MODEL_ROLES.chat, projectId }, [seat.model]);
  const effortSupport = agent?.capabilities.chatEffort ?? EFFORT_SUPPORT.native;
  const choices = effortSupport === EFFORT_SUPPORT.native ? nativeChoices(models, seat) : carriedChoices(models, seat);
  const modelName = choices.models.find((each) => each.value === choices.model)?.label ?? null;
  const runsOn = [title(seat.host), modelName, choices.effort].filter((part): part is string => part !== null && part !== "").join(" · ");
  return (
    <Group gap={4} wrap="nowrap">
      <Popover position="top-start" shadow="md" width={WIDTH} trapFocus {...RELEASES_FOCUS}>
        <Popover.Target>
          <Button size="compact-sm" variant="subtle" color="gray" maw="100%" aria-label={t("runsOn", { seat: runsOn })} rightSection={<IconChevronDown size={14} aria-hidden />} data-testid="chat-seat">
            <Text span size="xs" truncate>
              {runsOn}
            </Text>
          </Button>
        </Popover.Target>
        <Popover.Dropdown>
          <Stack gap="xs">
            <Select
              size="xs"
              comboboxProps={INSIDE}
              label={t("host")}
              data={usable.map((value) => ({ value, label: title(value) }))}
              value={seat.host}
              onChange={(value) => { if (value !== null && value !== seat.host) onChange({ host: value }); }}
              allowDeselect={false}
            />
            <Select
              size="xs"
              comboboxProps={INSIDE}
              label={t("model")}
              placeholder={t("defaultModel")}
              data={choices.models}
              value={choices.model}
              onChange={(value) => { const model = choices.modelFor(value); if (model !== seat.model) onChange({ model }); }}
              searchable
              clearable
            />
            <Select
              size="xs"
              comboboxProps={INSIDE}
              label={t("effort")}
              placeholder={effortSupport === EFFORT_SUPPORT.none ? t("effortInModel") : t("defaultEffort")}
              data={choices.efforts}
              value={choices.effort}
              onChange={(value) => { choices.pickEffort(value, onChange); }}
              disabled={effortSupport === EFFORT_SUPPORT.none}
              clearable
            />
            <Text size="xs" c="dimmed">{t("seatApart", { agent: title(seat.host) })}</Text>
          </Stack>
        </Popover.Dropdown>
      </Popover>
      <ModelFlag seat={seat.model === null ? null : { host: seat.host, ...(seat.connection === null ? {} : { connection: seat.connection }), model: seat.model }} />
    </Group>
  );
};
