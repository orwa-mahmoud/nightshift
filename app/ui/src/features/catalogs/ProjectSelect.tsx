import { NAMESPACES } from "@core/constants";
import { Anchor, Select, Skeleton, Text } from "@mantine/core";
import type { CatalogPlace } from "@shared/catalogs/scopes";
import { projectChoices, useProjectNames } from "@shared/project-names";
import { PROJECTS_LIST_PATH } from "@shared/project-tabs";
import { readyProjects, useProjects } from "@shared/projects/use-projects";
import { QueryState } from "@shared/ui/QueryState";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";

const FIELD_HEIGHT = 60;

/** The ready project something from the catalogs goes to: the page's own, or the one chosen; null when there is none. */
export const useChosenProject = (place: CatalogPlace) => {
  const projects = useProjects();
  const [chosen, setChosen] = useState<string | null>(place);
  const ready = readyProjects(projects.data);
  return { projects, ready, projectId: chosen ?? ready[0]?.id ?? null, choose: setChosen };
};

/** Asks which project, among the ready ones; where there is none, it says so and where to set one up. */
export const ProjectSelect = ({ label, chosen: { projects, ready, projectId, choose }, onChange }: Readonly<{ label: string; chosen: ReturnType<typeof useChosenProject>; /** Called after another project is chosen. */ onChange?: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.catalogs);
  const names = useProjectNames();
  return (
    <QueryState isPending={projects.isPending} error={projects.error} hasData={projects.data !== undefined} onRetry={() => void projects.refetch()} skeleton={<Skeleton height={FIELD_HEIGHT} radius="md" />}>
      {ready.length === 0 ? (
        <Text size="sm" data-testid="no-project">
          {t("dialog.noProject")}{" "}
          <Anchor component={Link} to={PROJECTS_LIST_PATH} size="sm">
            {t("dialog.setUpProject")}
          </Anchor>
        </Text>
      ) : (
        <Select
          label={label}
          value={projectId}
          onChange={(next) => {
            choose(next);
            onChange?.();
          }}
          data={projectChoices(ready, names)}
          allowDeselect={false}
          searchable
        />
      )}
    </QueryState>
  );
};
