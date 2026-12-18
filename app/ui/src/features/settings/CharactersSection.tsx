import { NAMESPACES } from "@core/constants";
import { Switch } from "@mantine/core";
import { useCharacterSettings, useUpdateSettings } from "@shared/settings/use-settings";
import { Section } from "@shared/ui/Section";
import { useTranslation } from "react-i18next";
import { SettingRow } from "./SettingRow";
import { SaveProblem } from "./SettingInputs";

/** How characters show: with plain view on, agents show by their agent and model alone. */
export const CharactersSection = () => {
  const { t } = useTranslation(NAMESPACES.settings);
  const { plain } = useCharacterSettings();
  const update = useUpdateSettings();
  return (
    <Section title={t("characters.title")}>
      <SettingRow label={t("characters.plain.label")} hint={t("characters.plain.hint")}>
        {(labelId) => (
          <Switch aria-labelledby={labelId} checked={plain} disabled={update.isPending} onChange={(event) => { update.mutate({ characters: { plain: event.currentTarget.checked } }); }} />
        )}
      </SettingRow>
      <SaveProblem error={update.error} />
    </Section>
  );
};
