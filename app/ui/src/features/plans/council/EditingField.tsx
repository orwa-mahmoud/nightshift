import type { CouncilEditing, CouncilParticipant, CouncilSettings, CouncilSettingsChange } from "@contracts/council";
import { COUNCIL_EDITING } from "@contracts/council";
import { NAMESPACES } from "@core/constants";
import { MultiSelect, Select, Stack } from "@mantine/core";
import { useClearButton } from "@shared/ui/use-clear-button";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { oneOf } from "./requests";
import { usePeople } from "./use-people";

/** Who edits the plan while the council talks, one participant or the ones named. */
export const EditingField = ({ value, participants, onChange }: Readonly<{ value: CouncilSettings["editing"] | undefined; participants: readonly CouncilParticipant[]; onChange: (change: CouncilSettingsChange) => void }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { t: tCommon } = useTranslation();
  const clearEditor = useClearButton({ label: t("council.settings.editor") });
  const { named, peopleWith } = usePeople(participants);
  // A mode that needs names waits for them before it is sent: the council refuses it without any.
  const [editingMode, setEditingMode] = useState<CouncilEditing | null>(null);
  const editing = editingMode ?? value?.mode ?? null;
  const editors = value?.mode === editing ? value.editors : [];
  const setEditing = (mode: CouncilEditing, chosen: readonly string[]) => {
    if (mode === COUNCIL_EDITING.named && chosen.length === 0) return;
    setEditingMode(null);
    onChange({ editing: { mode, editors: mode === COUNCIL_EDITING.one || mode === COUNCIL_EDITING.named ? [...chosen] : [] } });
  };
  return (
    <Stack gap={4}>
      <Select
        label={t("council.settings.editing")}
        {...(named ? {} : { description: t("council.settings.namedLater") })}
        placeholder={t("council.settings.councilDefault")}
        data={Object.values(COUNCIL_EDITING).map((option) => ({ value: option, label: t(`council.settings.editings.${option}`), disabled: option === COUNCIL_EDITING.named && !named }))}
        value={editing}
        onChange={(next) => {
          const mode = oneOf(Object.values(COUNCIL_EDITING), next);
          if (mode === null) return;
          setEditingMode(mode);
          setEditing(mode, []);
        }}
        allowDeselect={false}
      />
      {editing === COUNCIL_EDITING.one && named && (
        <Select
          label={t("council.settings.editor")}
          placeholder={t("council.settings.firstParticipant")}
          data={peopleWith(editors)}
          value={editors[0] ?? null}
          onChange={(next) => { setEditing(COUNCIL_EDITING.one, next === null ? [] : [next]); }}
          clearable
          clearButtonProps={clearEditor}
        />
      )}
      {editing === COUNCIL_EDITING.named && (
        <MultiSelect
          label={t("council.settings.editors")}
          description={t("council.settings.atLeastOne")}
          data={peopleWith(editors)}
          searchable
          nothingFoundMessage={tCommon("states.noMatch")}
          value={[...editors]}
          onChange={(next) => { setEditing(COUNCIL_EDITING.named, next); }}
        />
      )}
    </Stack>
  );
};
