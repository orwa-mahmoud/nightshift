import { NAMESPACES } from "@core/constants";
import { Button, Group, Stack, Text } from "@mantine/core";
import { projectTabPath } from "@shared/project-tabs";
import { InReadyProject } from "@shared/projects/InReadyProject";
import { useProjectTrail } from "@shared/projects/project-trail";
import { PageHeading } from "@shared/ui/PageActions";
import { Section } from "@shared/ui/Section";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";

/** An address of a shift the project does not have: said in its place, with where else to look for it. */
export const ShiftGone = ({ projectId, shiftId }: Readonly<{ projectId: string; shiftId: string }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const trail = useProjectTrail(projectId);
  return (
    <InReadyProject projectId={projectId}>
      <Stack gap="sm" data-testid="shift-gone">
        <PageHeading name={shiftId} trail={trail} />
        <Section>
          <Stack gap="sm" align="flex-start">
            <Text size="sm">{t("gone.body")}</Text>
            <Group gap="xs">
              <Button component={Link} to={projectTabPath(projectId, "shifts")}>
                {t("gone.openShifts")}
              </Button>
              <Button component={Link} to={projectTabPath(projectId, "archive")} variant="default">
                {t("openArchive")}
              </Button>
            </Group>
          </Stack>
        </Section>
      </Stack>
    </InReadyProject>
  );
};
