import { seatOf } from "@contracts/agents";
import type { CouncilContext } from "@contracts/council";
import { MODEL_ROLES } from "@contracts/settings";
import { NAMESPACES } from "@core/constants";
import { Group, Select, Stack, Text, TextInput } from "@mantine/core";
import { ModelFlag } from "@shared/agents/ModelFlag";
import { EffortGapWords, NoAgentWords } from "@shared/agents/SeatFields";
import { useAgents, useAgentTitle, useModelChoices } from "@shared/agents/use-agents";
import { EFFORT_GAPS, effortsOf } from "@shared/agents/efforts";
import { useCharacters } from "@shared/characters/api";
import { usePlainView } from "@shared/characters/characters";
import { useFormat } from "@shared/format";
import { useClearButtons } from "@shared/ui/use-clear-button";
import { useTranslation } from "react-i18next";
import { Fold } from "../Fold";
import { ContextField } from "./ContextField";
import { GroupsField } from "./GroupsField";
import { type SeatDraft } from "./requests";

/**
 * One participant's seat as the owner picks it: any agent, provider connection and model the app
 * discovered or the owner configured, its effort and a name; its groups, what it
 * reads and its character open on demand. Another model keeps the effort only while it takes it, and a list with nothing to pick
 * says why.
 */
export const SeatFields = ({ projectId, seat, groups, context, onChange, name, isFirst = false }: Readonly<{
  projectId: string;
  seat: SeatDraft;
  /** Groups already named in the council, offered for this seat. */
  groups: readonly string[];
  /** What the council's setting has a participant read; undefined while it is not known. */
  context: CouncilContext | undefined;
  onChange: (seat: SeatDraft) => void;
  /** What its fields are named by for a screen reader, such as "participant 2". */
  name: string;
  /** Whether its form opens on this seat, ready to pick its agent. */
  isFirst?: boolean;
}>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { t: tCommon } = useTranslation();
  const { overview, entries, agents } = useAgents();
  const title = useAgentTitle();
  const choices = useModelChoices({ connections: true, needs: "chat", role: MODEL_ROLES.chat, projectId, keep: [seat.choice] });
  const plain = usePlainView();
  const format = useFormat();
  const clearButton = useClearButtons();
  const characters = (useCharacters().data?.characters ?? []).filter((character) => !character.retired);
  const picked = seat.choice === null ? null : seatOf(seat.choice);
  const { efforts, gap } = effortsOf(agents, picked, "chat");
  const place = { name };
  const pickModel = (choice: string | null) => {
    const takes = effortsOf(agents, choice === null ? null : seatOf(choice), "chat").efforts;
    onChange({ ...seat, choice, effort: seat.effort !== null && takes.includes(seat.effort) ? seat.effort : null });
  };
  const effortSays = gap === null || gap === EFFORT_GAPS.unlisted ? t("council.seat.default") : t("council.seat.effortInModel");
  /** What was set of the fields that wait behind their button. */
  const set = [
    ...(seat.groups.length === 0 ? [] : [t("council.participants.inGroups", { groups: format.names(seat.groups) })]),
    ...(seat.context === null ? [] : [t("council.participants.reads", { what: t(`council.settings.contexts.${seat.context}`) })]),
    ...(seat.character === null || plain ? [] : [characters.find((character) => character.id === seat.character)?.name ?? seat.character]),
  ];
  const hint = t(plain ? "council.seat.moreHintPlain" : "council.seat.moreHint");
  return (
    <Stack gap="xs" data-testid="council-seat">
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
          {...(picked === null ? {} : { placeholder: effortSays })}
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
      <Fold label={t("council.seat.more")} name={t("council.seat.moreOf", place)} says={set.length === 0 ? hint : set.join(" · ")}>
        <Group align="flex-start" gap="xs">
          <GroupsField
            aria-label={t("council.seat.groupsOf", place)}
            groups={groups}
            value={seat.groups}
            onChange={(next) => { onChange({ ...seat, groups: next }); }}
            style={{ flex: 1, minInlineSize: 220 }}
          />
          <ContextField
            aria-label={t("council.seat.contextOf", place)}
            value={seat.context}
            council={context}
            onChange={(next) => { onChange({ ...seat, context: next }); }}
            style={{ flex: 1, minInlineSize: 220 }}
          />
          {!plain && (
            <Select
              label={t("council.seat.character")}
              description={t("council.seat.characterHint")}
              aria-label={t("council.seat.characterOf", place)}
              placeholder={t("council.seat.noCharacter")}
              data={characters.map((character) => ({ value: character.id, label: character.name }))}
              value={seat.character}
              onChange={(character) => { onChange({ ...seat, character }); }}
              searchable
              nothingFoundMessage={characters.length === 0 ? t("council.seat.noCharacters") : tCommon("states.noMatch")}
              clearable
              clearButtonProps={clearButton(t("council.seat.characterOf", place))}
              style={{ flex: 1, minInlineSize: 220 }}
            />
          )}
        </Group>
      </Fold>
    </Stack>
  );
};
