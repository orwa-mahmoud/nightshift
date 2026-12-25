import { PROFILES_CATALOG } from "@contracts/catalogs";
import { NAMESPACES } from "@core/constants";
import { Alert, Button, Group, Stack, Text } from "@mantine/core";
import { useFormat } from "@shared/format";
import { StateView } from "@shared/ui/StateView";
import { useTranslation } from "react-i18next";
import { useProfileCopy, useProfileReach } from "./api";
import { Refusal } from "./Refusal";

interface Props {
  readonly projectId: string;
  /** The key of the profile chosen for the project, or for a plan or a shift of it. */
  readonly profile: string;
  /** The project's name, where the page is not the project's own. */
  readonly projectName?: string;
}

/** Says that the project's teammates do not have the profile chosen, and offers to copy it to the project. Nothing waits for it: left alone, the profile is used as it is. */
export const TeammatesLack = ({ projectId, profile, projectName }: Props) => {
  const { t } = useTranslation(NAMESPACES.catalogs);
  const format = useFormat();
  const reach = useProfileReach(projectId, profile);
  const copy = useProfileCopy(projectId, profile);
  if (reach.error !== null) return <StateView state={{ kind: "failed", message: t("reach.unread"), onRetry: () => void reach.refetch() }} />;
  const lacking = reach.data?.teammatesLack ?? [];
  const own = lacking.find((entry) => entry.catalog === PROFILES_CATALOG);
  if (own === undefined) {
    return copy.isSuccess ? (
      <Text size="sm" c="dimmed" role="status">
        {t("reach.copied")}
      </Text>
    ) : null;
  }
  const along = lacking.filter((entry) => entry !== own).map((entry) => entry.title);
  return (
    <Alert color="blue" variant="light" role="note" data-testid="teammates-lack">
      <Stack gap="xs">
        <Text size="sm" fw={600}>
          {projectName === undefined ? t("reach.lack", { profile: own.title }) : t("reach.lackOn", { profile: own.title, project: projectName })}
        </Text>
        <Text size="sm">{t("reach.why")}</Text>
        {along.length > 0 && <Text size="sm">{t("reach.along", { names: format.names(along) })}</Text>}
        <Refusal error={copy.error} />
        <Group>
          <Button size="xs" variant="default" loading={copy.isPending} onClick={() => { copy.mutate(); }}>
            {t("reach.copy")}
          </Button>
        </Group>
      </Stack>
    </Alert>
  );
};
