import { type AgentModel, EFFORT_SUPPORT, seatOf, seatText } from "@contracts/agents";
import type { ChangeSessionRequest } from "@contracts/chat";
import { MODEL_ROLES } from "@contracts/settings";
import { NAMESPACES } from "@core/constants";
import { Group, Select, Stack, Text } from "@mantine/core";
import { connectionOf, useAgentChoices, useAgentTitle, useAgents } from "@shared/agents/use-agents";
import { HostMark } from "@shared/agents/HostMark";
import { ModelFlag } from "@shared/agents/ModelFlag";
import { familiesOf, spokenId, startingMember } from "@shared/agents/model-families";
import { EffortGapWords, ModelGapWords, NoAgentWords } from "@shared/agents/SeatFields";
import { seatFrom } from "@shared/agents/seat-from";
import { AGENT_FLAGS, type SeatOffer, useSeatOffer } from "@shared/agents/use-seat-offer";
import { useTranslation } from "react-i18next";
import { useSessions } from "@shared/chat/api";
import { type Choice, withSaved } from "@shared/ui/choices";
import { IN_POPOVER } from "@shared/ui/in-popover";
import { useClearButtons } from "@shared/ui/use-clear-button";
import { ChoiceMenu } from "./ChoiceMenu";

const WIDTH = 280;

/** What a conversation runs on: its agent, the connection it reaches a provider through, its model and its effort. */
export interface ChatSeat {
  readonly host: string;
  readonly connection: string | null;
  readonly model: string | null;
  readonly effort: string | null;
}

/** What the model and effort pickers offer, and the change picking in each makes; null for one that changes nothing. */
interface Choices {
  readonly models: readonly Choice[];
  readonly model: string | null;
  readonly withModel: (value: string | null) => ChangeSessionRequest | null;
  readonly efforts: readonly Choice[];
  readonly effort: string | null;
  readonly withEffort: (value: string | null) => ChangeSessionRequest | null;
}

/** An agent that takes the effort on its own: each model as listed, and the efforts the chosen one takes. An effort the next model does not take goes with the model it was chosen for. */
const nativeChoices = (offer: SeatOffer, seat: ChatSeat): Choices => ({
  models: offer.models,
  model: seat.model,
  withModel: (value) => {
    if (value === seat.model) return null;
    const isKept = seat.effort === null || offer.withModel(value ?? "").effort === seat.effort;
    return { model: value, ...(isKept ? {} : { effort: null }) };
  },
  efforts: offer.efforts,
  effort: seat.effort,
  withEffort: (value) => (value === seat.effort ? null : { effort: value }),
});

/**
 * An agent whose ids carry the effort, such as Cursor: one entry per model, and its efforts in the
 * effort picker. Picking either chooses the exact id the agent listed.
 */
const carriedChoices = (offer: SeatOffer, seat: ChatSeat): Choices => {
  const listed = offer.agent === undefined ? [] : (connectionOf(offer.agent, seat.connection)?.models ?? []);
  const families = familiesOf(offer.models.flatMap((choice) => listed.filter((model) => model.id === choice.value)));
  const family = families.find((each) => each.members.some((member) => member.id === seat.model));
  const model = family?.id ?? seat.model;
  const moveTo = (member: AgentModel | undefined) => (member === undefined || member.id === seat.model ? null : { model: member.id });
  return {
    models: withSaved(families.map((each) => ({ value: each.id, label: each.label })), [model], spokenId),
    model,
    withModel: (value) => {
      if (value === null) return seat.model === null ? null : { model: null };
      const picked = families.find((each) => each.id === value);
      return picked === undefined ? null : moveTo(startingMember(picked));
    },
    efforts: (family?.members ?? []).flatMap((member) => (member.carriedEffort === null ? [] : [{ value: member.carriedEffort, label: member.carriedEffort }])),
    effort: family?.members.find((member) => member.id === seat.model)?.carriedEffort ?? null,
    withEffort: (value) => (family === undefined ? null : moveTo(family.members.find((member) => member.carriedEffort === value) ?? startingMember(family))),
  };
};

/**
 * The agent, model and effort a conversation runs on; changing one moves the conversation, keeping
 * it. An agent with several connections is listed once for each, its default one under its name
 * alone, and a model left empty is that connection's default. The effort is offered as the model takes it, and where there is none to pick the picker
 * says why. It is the agent's sign, which opens all three.
 */
export const SeatPicker = ({ seat, projectId, onChange }: Readonly<{ seat: ChatSeat; projectId: string | null; onChange: (change: ChangeSessionRequest) => void }>) => {
  const { t } = useTranslation(NAMESPACES.chat);
  const { t: tCommon } = useTranslation();
  const { t: tAgents } = useTranslation(NAMESPACES.agents);
  const sessions = useSessions();
  const { agents } = useAgents();
  const title = useAgentTitle();
  const clearButton = useClearButtons();
  // The models in the person's order for conversations, without the ones hidden or turned off, save the one in use.
  const offer = useSeatOffer({ host: seatText(seatFrom({ ...seat, model: null, effort: null })), model: seat.model ?? "", effort: seat.effort ?? "" }, { use: "chat", role: MODEL_ROLES.chat, projectId });
  const hosts = sessions.data?.hosts ?? [];
  const hostOf = (value: string): string => seatOf(value)?.host ?? value;
  const isAnswered = (host: string): boolean => agents.some((agent) => agent.host === host);
  const reaches = useAgentChoices({ connections: true, needs: "chat", keep: [offer.picked] });
  // Those that have answered, each with its connections, and by name alone the ones still being asked.
  const usable = hosts.flatMap((host) => (isAnswered(host) ? reaches.filter(({ value }) => hostOf(value) === host) : [{ value: host, label: title(host) }]));
  const runOn = (value: string) => {
    const { host, connection } = seatOf(value) ?? { host: value };
    // Each connection has models of its own, so the one chosen on the last is left behind.
    if (host === seat.host) onChange({ connection: connection ?? null, model: null, effort: null });
    else onChange({ host, ...(connection === undefined ? {} : { connection }) });
  };
  const takesOwnEffort = (offer.agent?.capabilities.chatEffort ?? EFFORT_SUPPORT.native) === EFFORT_SUPPORT.native;
  const choices = takesOwnEffort ? nativeChoices(offer, seat) : carriedChoices(offer, seat);
  const effortGap = choices.efforts.length === 0 ? offer.effortGap : null;
  const modelName = choices.models.find((each) => each.value === choices.model)?.label;
  const runsOn = [offer.title, modelName, choices.effort].filter((part): part is string => part !== undefined && part !== null && part !== "").join(" · ");
  const move = (next: ChangeSessionRequest | null) => { if (next !== null) onChange(next); };
  return (
    <Group gap={4} wrap="nowrap">
      <ChoiceMenu sign={<HostMark host={seat.host} />} says={t("runsOn", { seat: runsOn })} width={WIDTH} testId="chat-seat">
        <Stack gap="xs">
          <Select
            size="xs"
            comboboxProps={IN_POPOVER}
            label={t("host")}
            description={usable.length === 0 ? <NoAgentWords reading={sessions.isPending} unread={sessions.isError} /> : undefined}
            data={withSaved(usable, [offer.picked ?? seat.host], () => offer.title)}
            value={offer.picked ?? seat.host}
            leftSection={<HostMark host={seat.host} size={16} />}
            renderOption={({ option }) => <Group gap="xs" wrap="nowrap"><HostMark host={hostOf(option.value)} size={16} />{option.label}</Group>}
            onChange={(value) => { if (value !== null && value !== offer.picked) runOn(value); }}
            allowDeselect={false}
          />
          <Select
            size="xs"
            comboboxProps={IN_POPOVER}
            label={t("model")}
            placeholder={t("defaultModel")}
            description={offer.modelGap === null ? undefined : <ModelGapWords gap={offer.modelGap} host={seat.host} agent={offer.title} />}
            data={choices.models}
            value={choices.model}
            onChange={(value) => { move(choices.withModel(value)); }}
            searchable
            nothingFoundMessage={choices.models.length === 0 ? undefined : tCommon("states.noMatch")}
            clearable
            clearButtonProps={clearButton(t("model"))}
          />
          <Select
            size="xs"
            comboboxProps={IN_POPOVER}
            label={t("effort")}
            placeholder={effortGap === null ? t("defaultEffort") : undefined}
            description={effortGap === null ? undefined : <EffortGapWords gap={effortGap} host={seat.host} agent={offer.title} />}
            data={choices.efforts}
            value={choices.effort}
            onChange={(value) => { move(choices.withEffort(value)); }}
            disabled={choices.efforts.length === 0}
            clearable
            clearButtonProps={clearButton(t("effort"))}
          />
          {takesOwnEffort && offer.effortGone && <Text size="xs" c="orange" role="status">{tAgents("seat.effort.gone", { effort: offer.seat.effort })}</Text>}
          <Text size="xs" c="dimmed">{t("seatApart", { agent: title(seat.host) })}</Text>
        </Stack>
      </ChoiceMenu>
      {offer.agentFlag === AGENT_FLAGS.gone && <Text size="xs" c="orange" role="status">{tAgents("seat.gone", { agent: offer.title })}</Text>}
      <ModelFlag seat={seatFrom(seat)} />
    </Group>
  );
};
