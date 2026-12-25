import type { FoundProject } from "@contracts/projects";
import { NAMESPACES } from "@core/constants";
import { Alert, Button, Checkbox, Group, Skeleton, Stack, Text } from "@mantine/core";
import { useState } from "react";
import { PathText } from "@shared/ui/PathText";
import { QueryState } from "@shared/ui/QueryState";
import { useTranslation } from "react-i18next";
import { useFoundProjects } from "./api";

/** The hint's shape while the agents' records are read, so the wait shows. */
const FoundProjectsSkeleton = () => {
  const { t } = useTranslation();
  return (
    <Alert color="blue" variant="light" aria-busy="true" aria-label={t("states.loading")} data-testid="found-projects-loading">
      <Stack gap="sm">
        <Skeleton height={14} width="30%" />
        <Skeleton height={12} width="65%" />
        {[0, 1, 2].map((row) => (
          <Skeleton key={row} height={18} width="45%" />
        ))}
        <Skeleton height={30} width={120} radius="sm" />
      </Stack>
    </Alert>
  );
};

/** On an empty list: the Nightshift projects the agents already worked in, all ticked, added in one go. */
export const FoundProjects = ({ onAdd }: Readonly<{ onAdd: (projects: readonly FoundProject[]) => Promise<void> }>) => {
  const { t } = useTranslation(NAMESPACES.projects);
  const found = useFoundProjects(true);
  const [skipped, setSkipped] = useState<ReadonlySet<string>>(new Set());
  const [adding, setAdding] = useState(false);
  const projects = found.data?.projects ?? [];
  const chosen = projects.filter((project) => !skipped.has(project.path));
  const toggle = (path: string) => {
    setSkipped((previous) => {
      const next = new Set(previous);
      if (next.has(path)) next.delete(path);
      else next.add(path);
      return next;
    });
  };
  const addChosen = async () => {
    setAdding(true);
    try {
      await onAdd(chosen);
    } finally {
      setAdding(false);
    }
  };
  return (
    <QueryState
      isPending={found.isPending}
      error={found.error}
      hasData={found.data !== undefined}
      onRetry={() => void found.refetch()}
      skeleton={<FoundProjectsSkeleton />}
      failureMessage={t("found.failed")}
    >
      {projects.length > 0 && (
        <Alert color="blue" variant="light" title={t("found.title")} data-testid="found-projects">
          <Stack gap="xs">
            <Text size="sm">{t("found.body")}</Text>
            {projects.map((project) => (
              <Checkbox
                key={project.path}
                checked={!skipped.has(project.path)}
                onChange={() => { toggle(project.path); }}
                label={
                  <Group gap="xs" wrap="nowrap">
                    <Text span size="sm" fw={500}>{project.name}</Text>
                    <PathText path={project.path} size="xs" c="dimmed" />
                  </Group>
                }
              />
            ))}
            <Group>
              <Button size="xs" loading={adding} disabled={chosen.length === 0} onClick={() => void addChosen()}>
                {t("found.add")}
              </Button>
            </Group>
          </Stack>
        </Alert>
      )}
    </QueryState>
  );
};
