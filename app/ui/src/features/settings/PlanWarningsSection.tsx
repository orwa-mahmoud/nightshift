import { PLAN_WARNINGS } from "@contracts/settings";
import { NAMESPACES } from "@core/constants";
import { Group, Switch } from "@mantine/core";
import { useClick } from "@shared/catalog/use-click";
import { usePlanWarnings } from "@shared/settings/use-settings";
import { Section } from "@shared/ui/Section";
import { StateView } from "@shared/ui/StateView";
import { useTranslation } from "react-i18next";
import { SettingRow } from "./SettingRow";

/** Which warnings about a plan the person wants, in every project that leaves it to them. */
export const PlanWarningsSection = () => {
  const { t } = useTranslation(NAMESPACES.settings);
  const wanted = usePlanWarnings();
  const { call, error } = useClick();
  return (
    <Section title={t("planWarnings.title")}>
      {PLAN_WARNINGS.map((warning) => (
        <SettingRow key={warning} label={t(`planWarnings.${warning}.label`)} hint={t(`planWarnings.${warning}.hint`)}>
          {(labelId) => (
            <Group justify="flex-end">
              <Switch aria-labelledby={labelId} checked={wanted[warning]} onChange={(event) => { call("planWarnings.set", { warning, on: event.currentTarget.checked }); }} />
            </Group>
          )}
        </SettingRow>
      ))}
      {error !== null && <StateView state={{ kind: "failed", message: error }} />}
    </Section>
  );
};
