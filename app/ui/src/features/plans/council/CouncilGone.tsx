import { NAMESPACES } from "@core/constants";
import { Button, Group, Stack, Text } from "@mantine/core";
import { projectTabPath } from "@shared/project-tabs";
import { InReadyProject } from "@shared/projects/InReadyProject";
import { useProjectTrail } from "@shared/projects/project-trail";
import { PageHeading } from "@shared/ui/PageActions";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";
import { planPagePath } from "../paths";

/** An address of a council the project does not have: said in its place, with the way to the plan it was about. */
export const CouncilGone = ({ projectId, planKey }: Readonly<{ projectId: string; planKey: string }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const trail = useProjectTrail(projectId, "plans");
  return (
    <InReadyProject projectId={projectId}>
      <Stack gap="sm" align="flex-start" data-testid="council-gone">
        <PageHeading name={t("council.label")} trail={trail} />
        <Text size="sm">{t("council.gone")}</Text>
        <Group gap="xs">
          <Button component={Link} to={planPagePath(projectId, planKey)}>
            {t("gone.openPlan")}
          </Button>
          <Button component={Link} to={projectTabPath(projectId, "plans")} variant="default">
            {t("gone.openPlans")}
          </Button>
        </Group>
      </Stack>
    </InReadyProject>
  );
};
