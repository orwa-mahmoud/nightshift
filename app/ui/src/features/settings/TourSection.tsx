import { NAMESPACES } from "@core/constants";
import { Button, Group } from "@mantine/core";
import { useUpdateSettings } from "@shared/settings/use-settings";
import { Section } from "@shared/ui/Section";
import { useTranslation } from "react-i18next";
import { SaveProblem } from "./SettingInputs";
import { SettingRow } from "./SettingRow";

/** The tour of the app: shown once on the first visit, and again whenever it is asked for. */
export const TourSection = () => {
  const { t } = useTranslation(NAMESPACES.settings);
  const update = useUpdateSettings();
  return (
    <Section title={t("tour.title")}>
      <SettingRow label={t("tour.label")} hint={t("tour.hint")}>
        {(labelId) => (
          <Group justify="flex-end">
            <Button variant="default" aria-describedby={labelId} loading={update.isPending} onClick={() => { update.mutate({ tourSeen: false }); }}>
              {t("tour.open")}
            </Button>
          </Group>
        )}
      </SettingRow>
      <SaveProblem error={update.error} />
    </Section>
  );
};
