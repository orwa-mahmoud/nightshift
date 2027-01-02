import type { ProjectSummary } from "@contracts/projects";
import { NAMESPACES } from "@core/constants";
import { Button, Stack } from "@mantine/core";
import { PROJECTS_LIST_PATH } from "@shared/project-tabs";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";
import { StateView } from "@shared/ui/StateView";
import { ProjectHeading } from "./ProjectHeading";

/** What every page of a project says while the project's folder is not there. */
export const ProjectGone = ({ project }: Readonly<{ project: ProjectSummary }>) => {
  const { t } = useTranslation(NAMESPACES.projects);
  return (
    <Stack gap="lg">
      <ProjectHeading project={project} />
      <Stack gap="sm" align="center" data-testid="project-gone">
        <StateView state={{ kind: "empty", message: t("gone", { path: project.path }) }} />
        <Button component={Link} to={PROJECTS_LIST_PATH}>
          {t("goneGo")}
        </Button>
      </Stack>
    </Stack>
  );
};
