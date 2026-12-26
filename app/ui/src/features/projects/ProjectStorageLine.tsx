import { STORAGE_STATES } from "@contracts/health";
import { NAMESPACES } from "@core/constants";
import { Group, Skeleton } from "@mantine/core";
import { useFormat } from "@shared/format";
import { useProjectStorage } from "@shared/projects/use-project-storage";
import { IconLine, LINE_ICON } from "@shared/ui/IconLine";
import { IconDatabase } from "@tabler/icons-react";
import { useTranslation } from "react-i18next";
import { storageHealthTo } from "./StorageBadge";

/** The height of the quiet line, kept while a first figure is still on its way. */
const LINE_HEIGHT = 18;

/** How much room a project's Nightshift folder takes, as a quiet line. A first look shows a skeleton in its place, never a 0. */
export const ProjectStorageLine = ({ projectId }: Readonly<{ projectId: string }>) => {
  const { t } = useTranslation(NAMESPACES.projects);
  const format = useFormat();
  const read = useProjectStorage(projectId);
  const storage = read.data;
  const to = storageHealthTo(projectId);
  if (read.isPending || storage?.state === STORAGE_STATES.unmeasured) {
    return (
      <Group gap={6} wrap="nowrap" h={LINE_HEIGHT} data-testid="storage-size-pending" aria-hidden>
        <Skeleton h={LINE_ICON} w={LINE_ICON} circle />
        <Skeleton h={12} w={72} />
      </Group>
    );
  }
  if (storage?.state === STORAGE_STATES.measured && storage.bytes !== null) {
    return (
      <IconLine icon={<IconDatabase size={LINE_ICON} style={{ flex: "none" }} />} to={to}>
        {t("storage.used", { size: format.bytes(storage.bytes) })}
      </IconLine>
    );
  }
  if (storage?.state === STORAGE_STATES.failed) {
    return (
      <IconLine icon={<IconDatabase size={LINE_ICON} style={{ flex: "none" }} />} to={to}>
        {t("storage.unread")}
      </IconLine>
    );
  }
  return null;
};
