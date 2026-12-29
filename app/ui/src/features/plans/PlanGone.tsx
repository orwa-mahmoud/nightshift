import { NAMESPACES } from "@core/constants";
import { Button, Group, Stack, Text } from "@mantine/core";
import { projectTabPath } from "@shared/project-tabs";
import { useProjectTrail } from "@shared/projects/project-trail";
import { PageHeading } from "@shared/ui/PageActions";
import { Section } from "@shared/ui/Section";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";
import { useBoard } from "./board/api";
import { Dispatched } from "./board/Dispatched";

/** A plan that no longer waits under its name: the shift its board started it as, when it did, and where else to look for it. */
export const PlanGone = ({ projectId, planKey }: Readonly<{ projectId: string; planKey: string }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const trail = useProjectTrail(projectId, "plans");
  const dispatched = useBoard(projectId, planKey).data?.dispatched ?? null;
  return (
    <Stack gap="sm" data-testid="plan-gone">
      <PageHeading name={planKey} trail={trail} />
      <Section>
        <Stack gap="sm" align="flex-start">
          {dispatched === null ? <Text size="sm">{t("gone.body")}</Text> : <Dispatched projectId={projectId} dispatched={dispatched} />}
          <Group gap="xs">
            <Button component={Link} to={projectTabPath(projectId, "shifts")}>
              {t("start.openShifts")}
            </Button>
            <Button component={Link} to={projectTabPath(projectId, "plans")} variant="default">
              {t("gone.openPlans")}
            </Button>
          </Group>
        </Stack>
      </Section>
    </Stack>
  );
};
