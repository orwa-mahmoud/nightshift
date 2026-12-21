import { HEALTH_STATES } from "@contracts/health";
import { NAMESPACES } from "@core/constants";
import { Button, Group, Stack } from "@mantine/core";
import { QueryState } from "@shared/ui/QueryState";
import { StateView } from "@shared/ui/StateView";
import { IconRefresh } from "@tabler/icons-react";
import { useTranslation } from "react-i18next";
import { useProjectHealth } from "./api";
import { Findings } from "./Findings";
import { Maintenance } from "./Maintenance";
import { Sharing } from "./Sharing";
import { SupportFile } from "./SupportFile";

/** One project's health, from its own page: its shifts, rules, hooks, watchman, deadline and the agent that runs it, then its maintenance and what it shares. */
export const HealthPanel = ({ projectId }: Readonly<{ projectId: string }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  const health = useProjectHealth(projectId);
  return (
    <Stack gap="md">
      <Group justify="flex-end">
        <Button size="xs" variant="default" leftSection={<IconRefresh size={14} />} loading={health.isFetching} onClick={() => void health.refetch()}>
          {t("refresh")}
        </Button>
      </Group>
      <QueryState isPending={health.isPending} error={health.error} hasData={health.data !== undefined} onRetry={() => void health.refetch()}>
        {health.data !== undefined &&
          (health.data.state === HEALTH_STATES.read ? (
            <Findings health={health.data} />
          ) : (
            <StateView state={health.data.state === HEALTH_STATES.notSetUp ? { kind: "empty", message: t("projects.notSetUp") } : { kind: "failed", message: t("projects.unread") }} />
          ))}
      </QueryState>
      {/* Each part loads on its own, at once, so a slow one never holds the others back. */}
      {health.data?.state !== HEALTH_STATES.notSetUp && (
        <>
          <Maintenance projectId={projectId} />
          <Sharing projectId={projectId} />
          <SupportFile projectId={projectId} />
        </>
      )}
    </Stack>
  );
};
