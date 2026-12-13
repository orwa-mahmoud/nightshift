import { NAMESPACES } from "@core/constants";
import { Switch } from "@mantine/core";
import { ApiError } from "@shared/api/client";
import { useCharacterSettings, useUpdateSettings } from "@shared/settings/use-settings";
import { Section } from "@shared/ui/Section";
import { StateView } from "@shared/ui/StateView";
import { useTranslation } from "react-i18next";
import { SettingRow } from "./SettingRow";

/** How characters show: with plain view on, agents show by their agent and model alone. */
export const CharactersSection = () => {
  const { t } = useTranslation(NAMESPACES.settings);
  const { t: tCommon } = useTranslation();
  const { plain } = useCharacterSettings();
  const update = useUpdateSettings();
  return (
    <Section title={t("characters.title")}>
      <SettingRow label={t("characters.plain.label")} hint={t("characters.plain.hint")}>
        {(labelId) => (
          <Switch aria-labelledby={labelId} checked={plain} disabled={update.isPending} onChange={(event) => { update.mutate({ characters: { plain: event.currentTarget.checked } }); }} />
        )}
      </SettingRow>
      {update.error !== null && <StateView state={{ kind: "failed", message: tCommon(`errors.${update.error instanceof ApiError ? update.error.code : "internal"}`) }} />}
    </Section>
  );
};
