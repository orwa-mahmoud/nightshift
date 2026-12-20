import { NAMESPACES } from "@core/constants";
import { Code, Stack, Text } from "@mantine/core";
import { useTranslation } from "react-i18next";

/** What moves a project an earlier version set up to where this one keeps its records. */
const MIGRATE = "ns migrate-state --apply";

/** Why nothing of an older project shows, and the command that brings it here. */
export const OlderProject = () => {
  const { t } = useTranslation(NAMESPACES.projects);
  return (
    <Stack gap={4} align="flex-start" data-testid="older-project">
      <Text size="sm">{t("older")}</Text>
      <Code dir="ltr">{MIGRATE}</Code>
    </Stack>
  );
};
