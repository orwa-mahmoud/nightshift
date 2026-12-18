import { NAMESPACES } from "@core/constants";
import { Button, Group } from "@mantine/core";
import { MORE_PAGES } from "@shared/more-pages";
import { Section } from "@shared/ui/Section";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";
import { SettingRow } from "./SettingRow";

/** The pages a person seldom needs, each with what it is for. */
export const MoreSection = () => {
  const { t } = useTranslation(NAMESPACES.settings);
  const { t: tCommon } = useTranslation();
  return (
    <Section title={t("more.title")}>
      {MORE_PAGES.map(({ id, path, icon: Icon, labelKey }) => (
        <SettingRow key={id} label={tCommon(`nav.${labelKey}`)} hint={t(`more.pages.${id}`)}>
          {(labelId) => (
            <Group justify="flex-end">
              <Button component={Link} to={path} variant="default" leftSection={<Icon size={16} />} aria-describedby={labelId}>
                {t("more.open")}
              </Button>
            </Group>
          )}
        </SettingRow>
      ))}
    </Section>
  );
};
