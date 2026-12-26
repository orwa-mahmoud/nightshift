import { STORAGE_COLOURS, STORAGE_STATES } from "@contracts/health";
import { NAMESPACES } from "@core/constants";
import { Badge } from "@mantine/core";
import { useFormat } from "@shared/format";
import { projectTabPath } from "@shared/project-tabs";
import { useProjectStorage } from "@shared/projects/use-project-storage";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";

const COLOUR_OF = {
  [STORAGE_COLOURS.warn]: "yellow",
  [STORAGE_COLOURS.alert]: "red",
} as const;

/** The Health storage part a project's badge and size line both open. */
export const storageHealthTo = (projectId: string): string => `${projectTabPath(projectId, "health")}&part=tidy#storage`;

/** A project over a storage limit: its total and words for the colour, opening Health. Under both limits, nothing. */
export const StorageBadge = ({ projectId }: Readonly<{ projectId: string }>) => {
  const { t } = useTranslation(NAMESPACES.projects);
  const format = useFormat();
  const read = useProjectStorage(projectId);
  const storage = read.data;
  if (storage?.state !== STORAGE_STATES.measured || storage.bytes === null) return null;
  if (storage.colour !== STORAGE_COLOURS.warn && storage.colour !== STORAGE_COLOURS.alert) return null;
  return (
    <Badge
      component={Link}
      to={storageHealthTo(projectId)}
      color={COLOUR_OF[storage.colour]}
      variant="light"
      style={{ flex: "none", alignSelf: "flex-start", cursor: "pointer" }}
      data-testid="storage-badge"
      onClick={(event) => { event.stopPropagation(); }}
    >
      {t(`storage.${storage.colour}`, { size: format.bytes(storage.bytes) })}
    </Badge>
  );
};
