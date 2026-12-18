import { seatOf } from "@contracts/agents";
import { COUNCIL_CONTEXTS } from "@contracts/council";
import { MODEL_ROLES } from "@contracts/settings";
import { NAMESPACES } from "@core/constants";
import { Group, Select, TagsInput, TextInput } from "@mantine/core";
import { ModelFlag } from "@shared/agents/ModelFlag";
import { useModelChoices } from "@shared/agents/use-agents";
import { useEfforts } from "@shared/agents/use-efforts";
import { useCharacters } from "@shared/characters/api";
import { usePlainView } from "@shared/characters/characters";
import { useTranslation } from "react-i18next";
import { oneOf, type SeatDraft } from "./requests";

/**
 * One participant's seat as the owner picks it: any agent, provider connection and model the app
 * discovered or the owner configured, its effort, and an optional label, groups, context and
 * character.
 */
export const SeatFields = ({ projectId, seat, groups, onChange, name }: Readonly<{
  projectId: string;
  seat: SeatDraft;
  /** Groups already named in the council, offered for this seat. */
  groups: readonly string[];
  onChange: (seat: SeatDraft) => void;
  /** What its fields are named by for a screen reader, such as "participant 2". */
  name: string;
}>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const choices = useModelChoices({ connections: true, needs: "chat", role: MODEL_ROLES.chat, projectId, keep: [seat.choice] });
  const { efforts, applies } = useEfforts(seat.choice);
  const plain = usePlainView();
  const characters = (useCharacters().data?.characters ?? []).filter((character) => !character.retired);
  const place = { name };
  return (
    <Group align="flex-end" gap="xs" data-testid="council-seat">
      <Select
        label={t("council.seat.model")}
        aria-label={t("council.seat.modelOf", place)}
        placeholder={t("council.seat.modelPlaceholder")}
        data={choices}
        value={seat.choice}
        onChange={(choice) => { onChange({ ...seat, choice, effort: null }); }}
        searchable
        comboboxProps={{ withinPortal: false }}
        style={{ flex: 2, minInlineSize: 200 }}
      />
      <Select
        label={t("council.seat.effort")}
        aria-label={t("council.seat.effortOf", place)}
        placeholder={applies ? t("council.seat.defaultEffort") : t("council.seat.effortInModel")}
        data={efforts}
        value={seat.effort}
        onChange={(effort) => { onChange({ ...seat, effort }); }}
        disabled={!applies || seat.choice === null}
        clearable
        comboboxProps={{ withinPortal: false }}
        style={{ flex: 1, minInlineSize: 120 }}
      />
      <TextInput
        label={t("council.seat.label")}
        aria-label={t("council.seat.labelOf", place)}
        placeholder={t("council.seat.labelPlaceholder")}
        value={seat.label}
        onChange={(event) => { onChange({ ...seat, label: event.currentTarget.value }); }}
        style={{ flex: 1, minInlineSize: 120 }}
      />
      <TagsInput
        label={t("council.seat.groups")}
        aria-label={t("council.seat.groupsOf", place)}
        data={[...groups]}
        value={[...seat.groups]}
        onChange={(next) => { onChange({ ...seat, groups: next }); }}
        comboboxProps={{ withinPortal: false }}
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
        comboboxProps={{ withinPortal: false }}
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
          clearable
          comboboxProps={{ withinPortal: false }}
          style={{ flex: 1, minInlineSize: 140 }}
        />
      )}
      {seat.choice !== null && <ModelFlag seat={seatOf(seat.choice)} />}
    </Group>
  );
};
