import { type AgentSession, SESSION_POINTERS, type SessionPointer } from "@contracts/agent-sessions";
import { NAMESPACES } from "@core/constants";
import { Badge, Stack, Text } from "@mantine/core";
import { IconLine, LINE_ICON } from "@shared/ui/IconLine";
import { IconGavel, IconMoonStars } from "@tabler/icons-react";
import { useTranslation } from "react-i18next";
import { FOLDERS, folderOf } from "./sessions";
import { pointerPath } from "./words";

/** Marks a session that a process works now. */
export const RunningMark = ({ session }: Readonly<{ session: AgentSession }>) => {
  const { t } = useTranslation(NAMESPACES.controlRoom);
  return session.running === true ? <Badge variant="light" color="teal" tt="none" style={{ flex: "none" }}>{t("storage.running.yes")}</Badge> : null;
};

/** Marks a session whose project is deleted, or was in the system's temporary folder. */
export const FolderMark = ({ session }: Readonly<{ session: AgentSession }>) => {
  const { t } = useTranslation(NAMESPACES.controlRoom);
  const folder = folderOf(session);
  if (folder !== FOLDERS.gone && folder !== FOLDERS.temporary) return null;
  return <Badge variant="light" color={folder === FOLDERS.gone ? "orange" : "gray"} tt="none" style={{ flex: "none" }}>{t(`storage.folder.${folder}`)}</Badge>;
};

/** The shifts and decisions of Nightshift that point to a session, each leading to its page; no more than `most` of them by name. */
export const PointerLinks = ({ pointers, most = pointers.length }: Readonly<{ pointers: readonly SessionPointer[]; most?: number }>) => {
  const { t } = useTranslation(NAMESPACES.controlRoom);
  const left = pointers.length - most;
  return (
    <Stack gap={2} miw={0}>
      {pointers.slice(0, most).map((pointer) => (
        <IconLine key={`${pointer.kind}/${pointer.projectId}/${pointer.id}`} icon={pointer.kind === SESSION_POINTERS.shift ? <IconMoonStars size={LINE_ICON} style={{ flex: "none" }} /> : <IconGavel size={LINE_ICON} style={{ flex: "none" }} />} to={pointerPath(pointer)}>
          <bdi>{pointer.title}</bdi>
        </IconLine>
      ))}
      {left > 0 && <Text size="xs" c="dimmed">{t("storage.pointers.more", { count: left })}</Text>}
    </Stack>
  );
};
