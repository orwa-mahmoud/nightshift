import { NAMESPACES } from "@core/constants";
import { Button, Group } from "@mantine/core";
import { useClick } from "@shared/catalog/use-click";
import { Section } from "@shared/ui/Section";
import { StateView } from "@shared/ui/StateView";
import { TOUR_OPEN } from "@shared/ui/tour-target";
import { useTranslation } from "react-i18next";
import { SettingRow } from "./SettingRow";

/** The tour of the app: shown once on the first visit, and again whenever it is asked for. */
export const TourSection = () => {
  const { t } = useTranslation(NAMESPACES.settings);
  const { call, busy, error } = useClick();
  return (
    <Section title={t("tour.title")}>
      <SettingRow label={t("tour.label")} hint={t("tour.hint")}>
        {(labelId) => (
          <Group justify="flex-end">
            <Button variant="default" aria-describedby={labelId} loading={busy !== null} onClick={() => { call(TOUR_OPEN, {}); }}>
              {t("tour.open")}
            </Button>
          </Group>
        )}
      </SettingRow>
      {error !== null && <StateView state={{ kind: "failed", message: error }} />}
    </Section>
  );
};
