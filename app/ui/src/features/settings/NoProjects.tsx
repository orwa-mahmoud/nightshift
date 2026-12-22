import { NAMESPACES } from "@core/constants";
import { Anchor, Text } from "@mantine/core";
import { PROJECTS_LIST_PATH } from "@shared/project-tabs";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";

/** What stands where projects are chosen while none is set up, and where to set one up. */
export const NoProjects = () => {
  const { t } = useTranslation(NAMESPACES.settings);
  return (
    <Text size="sm" c="dimmed">
      {t("project.none")}{" "}
      <Anchor inherit component={Link} to={PROJECTS_LIST_PATH}>
        {t("project.open")}
      </Anchor>
    </Text>
  );
};
