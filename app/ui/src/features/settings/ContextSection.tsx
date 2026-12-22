import { CONTEXT_THRESHOLDS, type ContextThresholds } from "@contracts/settings";
import { NAMESPACES } from "@core/constants";
import { isWholeWithin } from "@shared/hooks/use-saved-number";
import { useContextThresholds, useUpdateSettings } from "@shared/settings/use-settings";
import { Section } from "@shared/ui/Section";
import { useTranslation } from "react-i18next";
import { SaveProblem, SettingNumber } from "./SettingInputs";
import { SettingRow } from "./SettingRow";

/** Room in a conversation: the shares of a model's window from which the ring by the composer turns amber, then red. */
export const ContextSection = () => {
  const { t } = useTranslation(NAMESPACES.settings);
  const thresholds = useContextThresholds();
  const update = useUpdateSettings();
  const field = (name: keyof ContextThresholds, min: number, max: number) => (
    <SettingRow label={t(`context.${name}.label`)} hint={t(`context.${name}.hint`)}>
      {(labelId) => (
        <SettingNumber
          labelId={labelId}
          value={thresholds[name]}
          saving={update.isPending}
          takes={isWholeWithin(min, max)}
          needs={t("context.needs", { min, max })}
          onSave={(value) => { update.mutate({ contextThresholds: { [name]: value } }); }}
          min={min}
          max={max}
          step={5}
          suffix="%"
          allowDecimal={false}
        />
      )}
    </SettingRow>
  );
  return (
    <Section title={t("context.title")}>
      {/* Amber never comes after red: each is held to the other's side. */}
      {field("amber", CONTEXT_THRESHOLDS.min, thresholds.red)}
      {field("red", thresholds.amber, CONTEXT_THRESHOLDS.max)}
      <SaveProblem error={update.error} />
    </Section>
  );
};
