import { seatOf } from "@contracts/agents";
import { COUNCIL_CONTEXTS } from "@contracts/council";
import { MODEL_ROLES } from "@contracts/settings";
import { NAMESPACES } from "@core/constants";
import { Group, Select, Stack, Text, TextInput } from "@mantine/core";
import { ModelFlag } from "@shared/agents/ModelFlag";
import { EffortGapWords, NoAgentWords } from "@shared/agents/SeatFields";
import { useAgents, useAgentTitle, useModelChoices } from "@shared/agents/use-agents";
import { EFFORT_GAPS, effortsOf } from "@shared/agents/use-efforts";
import { useCharacters } from "@shared/characters/api";
import { usePlainView } from "@shared/characters/characters";
import { useClearButtons } from "@shared/ui/use-clear-button";
import { useTranslation } from "react-i18next";
import { GroupsField } from "./GroupsField";
import { oneOf, type SeatDraft } from "./requests";

/**
 * One participant's seat as the owner picks it: any agent, provider connection and model the app
 * discovered or the owner configured, its effort, and an optional label, groups, context and
 * character. Another model keeps the effort only while it takes it, and a list with nothing to pick
 * says why.
 */
export const SeatFields = ({ projectId, seat, groups, onChange, name, isFirst = false }: Readonly<{
  projectId: string;
  seat: SeatDraft;
  /** Groups already named in the council, offered for this seat. */
  groups: readonly string[];
  onChange: (seat: SeatDraft) => void;
  /** What its fields are named by for a screen reader, such as "participant 2". */
  name: string;
  /** Whether its form opens on this seat, ready to pick its agent. */
  isFirst?: boolean;
}>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { t: tCommon } = useTranslation();
  const { t: tAgents } = useTranslation(NAMESPACES.agents);
  const { overview, entries, agents } = useAgents();
  const title = useAgentTitle();
  const choices = useModelChoices({ connections: true, needs: "chat", role: MODEL_ROLES.chat, projectId, keep: [seat.choice] });
  const plain = usePlainView();
  const clearButton = useClearButtons();
  const characters = (useCharacters().data?.characters ?? []).filter((character) => !character.retired);
  const picked = seat.choice === null ? null : seatOf(seat.choice);
  const { efforts, gap } = effortsOf(agents, picked, "chat");
  const place = { name };
  const pickModel = (choice: string | null) => {
    const takes = effortsOf(agents, choice === null ? null : seatOf(choice), "chat").efforts;
    onChange({ ...seat, choice, effort: seat.effort !== null && takes.includes(seat.effort) ? seat.effort : null });
  };
  const effortSays = (): string => {
    if (picked === null) return tAgents("seat.model.agentFirst");
    return gap === null || gap === EFFORT_GAPS.unlisted ? t("council.seat.defaultEffort") : t("council.seat.effortInModel");
  };
  return (
    <Stack gap={4} data-testid="council-seat">
      <Group align="flex-start" gap="xs">
        <Select
          label={t("council.seat.model")}
          aria-label={t("council.seat.modelOf", place)}
          placeholder={t("council.seat.modelPlaceholder")}
          data={choices}
          value={seat.choice}
          onChange={pickModel}
          searchable
          nothingFoundMessage={tCommon("states.noMatch")}
          required
          openOnFocus={!isFirst}
          autoFocus={isFirst}
          {...(isFirst ? { "data-autofocus": true } : {})}
          style={{ flex: 2, minInlineSize: 200 }}
        />
        <Select
          label={t("council.seat.effort")}
          aria-label={t("council.seat.effortOf", place)}
          placeholder={effortSays()}
          data={efforts}
          value={seat.effort}
          onChange={(effort) => { onChange({ ...seat, effort }); }}
          disabled={efforts.length === 0}
          clearable
          clearButtonProps={clearButton(t("council.seat.effortOf", place))}
          style={{ flex: 1, minInlineSize: 120 }}
        />
        <TextInput
          label={t("council.seat.label")}
          aria-label={t("council.seat.labelOf", place)}
          placeholder={t("council.seat.labelPlaceholder")}
          value={seat.label}
          onChange={(event) => { onChange({ ...seat, label: event.currentTarget.value }); }}
          dir="auto"
          style={{ flex: 1, minInlineSize: 120 }}
        />
        <GroupsField
          aria-label={t("council.seat.groupsOf", place)}
          groups={groups}
          value={seat.groups}
          onChange={(next) => { onChange({ ...seat, groups: next }); }}
          style={{ flex: 1, minInlineSize: 140 }}
        />
        <Select
          label={t("council.seat.context")}
          aria-label={t("council.seat.contextOf", place)}
          placeholder={t("council.followsCouncil")}
          data={Object.values(COUNCIL_CONTEXTS).map((value) => ({ value, label: t(`council.settings.contexts.${value}`) }))}
          value={seat.context}
          onChange={(context) => { onChange({ ...seat, context: oneOf(Object.values(COUNCIL_CONTEXTS), context) }); }}
          clearable
          clearButtonProps={clearButton(t("council.seat.contextOf", place))}
          style={{ flex: 1, minInlineSize: 140 }}
        />
        {!plain && (
          <Select
            label={t("council.seat.character")}
            aria-label={t("council.seat.characterOf", place)}
            placeholder={t("council.seat.characterPlaceholder")}
            data={characters.map((character) => ({ value: character.id, label: character.name }))}
            value={seat.character}
            onChange={(character) => { onChange({ ...seat, character }); }}
            searchable
            nothingFoundMessage={characters.length === 0 ? t("council.seat.noCharacters") : tCommon("states.noMatch")}
            clearable
            clearButtonProps={clearButton(t("council.seat.characterOf", place))}
            style={{ flex: 1, minInlineSize: 140 }}
          />
        )}
      </Group>
      {choices.length === 0 && (
        <Text size="xs" c="dimmed">
          <NoAgentWords reading={overview.isPending || entries.some(({ query }) => query.isPending)} unread={overview.isError} />
        </Text>
      )}
      {picked !== null && gap !== null && (
        <Text size="xs" c="dimmed">
          <EffortGapWords gap={gap} host={picked.host} agent={title(picked.host)} />
        </Text>
      )}
      <ModelFlag seat={picked} />
    </Stack>
  );
};
