import type { ProjectSummary } from "@contracts/projects";
import { NAMESPACES } from "@core/constants";
import { useRecordsFolder } from "@shared/projects/RecordsFolder";
import { keepsRecords } from "@shared/projects/use-projects";
import { PageAction } from "@shared/ui/PageActions";
import { IconFolderSymlink } from "@tabler/icons-react";
import { useTranslation } from "react-i18next";

/** The folder a project keeps its records in, among the actions of its page, once it has them. */
export const RecordsFolderAction = ({ project }: Readonly<{ project: ProjectSummary }>) => {
  const { t } = useTranslation(NAMESPACES.projects);
  const openRecords = useRecordsFolder();
  if (openRecords === null || !keepsRecords(project)) return null;
  return <PageAction label={t("records.open")} icon={<IconFolderSymlink size={16} />} onClick={() => { openRecords(project.id); }} />;
};
