import { PROJECT_STATES, type ProjectSummary } from "@contracts/projects";
import { NAMESPACES } from "@core/constants";
import { ActionIcon, Box, Menu } from "@mantine/core";
import { useRecordsFolder } from "@shared/projects/RecordsFolder";
import { recordsOf } from "@shared/projects/use-projects";
import { ConfirmDialog } from "@shared/ui/ConfirmButton";
import { IconDots, IconFolderMinus, IconFolderSymlink } from "@tabler/icons-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";

/** What a person does to a project on the list itself: changes the folder its records are in, once it has them, or takes it off. Its own presses never open the project under it. */
export const ProjectMenu = ({ project, onRemove }: Readonly<{ project: ProjectSummary; onRemove: (project: ProjectSummary) => void }>) => {
  const { t } = useTranslation(NAMESPACES.projects);
  const [asking, setAsking] = useState(false);
  const openRecords = useRecordsFolder();
  const hasRecords = project.state !== PROJECT_STATES.notSetUp && recordsOf(project) !== null;
  return (
    <Box style={{ flex: "none" }} onClick={(event) => { event.stopPropagation(); }}>
      <Menu position="bottom-end" withinPortal>
        <Menu.Target>
          <ActionIcon variant="subtle" color="gray" aria-label={t("more", { name: project.name })}>
            <IconDots size={16} />
          </ActionIcon>
        </Menu.Target>
        <Menu.Dropdown>
          {hasRecords && openRecords !== null && (
            <Menu.Item leftSection={<IconFolderSymlink size={16} />} onClick={() => { openRecords(project.id); }}>
              {t("records.open")}
            </Menu.Item>
          )}
          <Menu.Item leftSection={<IconFolderMinus size={16} />} onClick={() => { setAsking(true); }}>
            {t("remove")}
          </Menu.Item>
        </Menu.Dropdown>
      </Menu>
      <ConfirmDialog opened={asking} title={t("removeTitle", { name: project.name })} body={t("removeHint")} action={t("remove")} onClose={() => { setAsking(false); }} onConfirm={() => { onRemove(project); }} />
    </Box>
  );
};
