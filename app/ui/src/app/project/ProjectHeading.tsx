import type { ProjectSummary } from "@contracts/projects";
import { useProjectNames } from "@shared/project-names";
import { PROJECTS_LIST_PATH } from "@shared/project-tabs";
import { PageHeading } from "@shared/ui/PageActions";
import { useTranslation } from "react-i18next";

/** The name of a project over its page, with the way back to the list and the folder it is in. */
export const ProjectHeading = ({ project }: Readonly<{ project: ProjectSummary }>) => {
  const { t } = useTranslation();
  const names = useProjectNames();
  return (
    <PageHeading
      name={names.get(project.id) ?? project.name}
      trail={[{ label: t("nav.projects"), to: PROJECTS_LIST_PATH }]}
      info={<span dir="ltr" style={{ fontFamily: "var(--mantine-font-family-monospace)" }}>{project.path}</span>}
    />
  );
};
