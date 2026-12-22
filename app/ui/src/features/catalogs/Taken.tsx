import { NAMESPACES } from "@core/constants";
import { Alert, Anchor, Text } from "@mantine/core";
import { usePlans } from "@shared/plans/use-plans";
import { projectPlanPath } from "@shared/project-tabs";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";

/** The plan that just took an entry's ready item. */
export interface TakenBy {
  /** The entry's key. */
  readonly entry: string;
  readonly projectId: string;
  readonly plan: string;
}

/** Says which plan took an entry's ready item, with the way to it. */
export const Taken = ({ by, onClose }: Readonly<{ by: TakenBy; onClose: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.catalogs);
  const plan = usePlans(by.projectId).data?.plans.find((each) => each.name === by.plan);
  return (
    <Alert color="teal" variant="light" role="status" withCloseButton onClose={onClose} data-testid="entry-taken">
      <Text size="sm">
        {t("done.used", { plan: by.plan })}{" "}
        {plan !== undefined && (
          <Anchor component={Link} to={projectPlanPath(by.projectId, plan.key)} size="sm">
            {t("done.openPlan")}
          </Anchor>
        )}
      </Text>
    </Alert>
  );
};
