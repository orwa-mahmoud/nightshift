import type { ProjectSummary } from "@contracts/projects";
import { NAMESPACES } from "@core/constants";
import { PageAction } from "@shared/ui/PageActions";
import { IconFolderMinus } from "@tabler/icons-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { useNavigate } from "react-router";
import { PROJECTS_PATHS } from "./paths";
import { handedOver } from "./removed";
import { RemoveProjectDialog } from "./RemoveProjectDialog";

/** The removal of a project among the actions of its page, which leads back to the list once it is gone. */
export const RemoveProjectAction = ({ project }: Readonly<{ project: ProjectSummary }>) => {
  const { t } = useTranslation(NAMESPACES.projects);
  const navigate = useNavigate();
  const [open, setOpen] = useState(false);
  return (
    <>
      <PageAction label={t("removal.open")} icon={<IconFolderMinus size={16} />} onClick={() => { setOpen(true); }} />
      <RemoveProjectDialog project={open ? project : null} onClose={() => { setOpen(false); }} onRemoved={(removed) => void navigate(PROJECTS_PATHS.list, { state: handedOver(removed) })} />
    </>
  );
};
