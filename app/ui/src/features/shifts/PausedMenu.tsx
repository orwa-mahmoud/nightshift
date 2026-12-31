import type { ShiftSummary } from "@contracts/shifts";
import { NAMESPACES } from "@core/constants";
import { ActionIcon, Box, Menu, Tooltip } from "@mantine/core";
import { plainWords } from "@shared/markdown/parse";
import { isArchivable, isPaused } from "@shared/shifts/standing";
import { PageAction } from "@shared/ui/PageActions";
import { IconArchive, IconDots, IconTrash } from "@tabler/icons-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";

interface ClosingProps {
  readonly shift: ShiftSummary;
  readonly onArchive: () => void;
  readonly onDelete: () => void;
}

/** How a person closes the shift whose page is open, in the page's menu: archives a finished or paused one, or deletes a paused one instead of going on with it. */
export const ClosingActions = ({ shift, onArchive, onDelete }: ClosingProps) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  return (
    <>
      {isArchivable(shift) && <PageAction label={t(isPaused(shift) ? "pausedMenu.archive" : "archiving.label")} icon={<IconArchive size={16} />} onClick={onArchive} />}
      {isPaused(shift) && <PageAction label={t("pausedMenu.delete")} icon={<IconTrash size={16} />} destructive onClick={onDelete} />}
    </>
  );
};

/** The same two on the shift's card in a list, behind three dots. Its own presses never open the shift under it. */
export const PausedMenu = ({ shift, disabled = false, onArchive, onDelete }: ClosingProps & Readonly<{ disabled?: boolean }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const [open, setOpen] = useState(false);
  if (!isPaused(shift)) return null;
  const label = t("pausedMenu.label", { title: plainWords(shift.title) });
  return (
    <Box style={{ flex: "none" }} onClick={(event) => { event.stopPropagation(); }}>
      <Menu position="bottom-end" withinPortal opened={open} onChange={setOpen}>
        <Tooltip label={t("pausedMenu.hint")} openDelay={300} disabled={open}>
          <Menu.Target>
            <ActionIcon variant="subtle" color="gray" disabled={disabled} aria-label={label} data-testid="paused-menu">
              <IconDots size={16} />
            </ActionIcon>
          </Menu.Target>
        </Tooltip>
        <Menu.Dropdown>
          <Menu.Item leftSection={<IconArchive size={16} />} onClick={onArchive}>{t("pausedMenu.archive")}</Menu.Item>
          <Menu.Divider />
          <Menu.Item color="red" leftSection={<IconTrash size={16} />} onClick={onDelete}>{t("pausedMenu.delete")}</Menu.Item>
        </Menu.Dropdown>
      </Menu>
    </Box>
  );
};
