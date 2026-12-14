import { EFFORT_SUPPORT } from "@contracts/agents";
import type { ChangeSessionRequest } from "@contracts/chat";
import { MODEL_ROLES, modelConnectionKey } from "@contracts/settings";
import { NAMESPACES } from "@core/constants";
import { Group, Select, Stack } from "@mantine/core";
import { connectionOf, modelLabel, useAgentTitle, useAgents } from "@shared/agents/use-agents";
import { ModelFlag } from "@shared/agents/ModelFlag";
import { pickable } from "@shared/agents/model-choices";
import { useModelPreferences } from "@shared/settings/use-settings";
import { useTranslation } from "react-i18next";
import { useSessions } from "@shared/chat/api";

/** What a conversation runs on: its agent, the connection it reaches a provider through, its model and its effort. */
export interface ChatSeat {
  readonly host: string;
  readonly connection: string | null;
  readonly model: string | null;
  readonly effort: string | null;
}

/**
 * The agent, model and effort a conversation runs on; changing one moves the conversation, keeping
 * it. The connection is the one Settings names for the agent, and a model left empty is its
 * default. The effort is offered as the model takes it, and where an agent has no way to apply
 * one the picker says so instead.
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
  const efforts = models.find((model) => model.id === seat.model)?.efforts ?? [];
  const known = [...new Set([...(efforts.length > 0 ? efforts : models.flatMap((model) => model.efforts)), ...(seat.effort === null ? [] : [seat.effort])])];
  const effortSupport = agent?.capabilities.chatEffort ?? EFFORT_SUPPORT.native;
  return (
    <Stack gap={4}>
      <Group gap="xs" grow>
        <Select
          size="xs"
          aria-label={t("host")}
          data={usable.map((value) => ({ value, label: title(value) }))}
          value={seat.host}
          onChange={(value) => { if (value !== null && value !== seat.host) onChange({ host: value }); }}
          allowDeselect={false}
        />
        <Select
          size="xs"
          aria-label={t("model")}
          placeholder={t("defaultModel")}
          data={models.map((model) => ({ value: model.id, label: modelLabel(model) }))}
          value={seat.model}
          onChange={(value) => { if (value !== seat.model) onChange({ model: value }); }}
          searchable
          clearable
        />
        <Select
          size="xs"
          aria-label={t("effort")}
          placeholder={effortSupport === EFFORT_SUPPORT.none ? t("effortInModel") : t("defaultEffort")}
          data={known}
          value={seat.effort}
          onChange={(value) => { if (value !== seat.effort) onChange({ effort: value }); }}
          disabled={effortSupport === EFFORT_SUPPORT.none}
          clearable
        />
      </Group>
      <ModelFlag seat={seat.model === null ? null : { host: seat.host, ...(seat.connection === null ? {} : { connection: seat.connection }), model: seat.model }} />
    </Stack>
  );
};
