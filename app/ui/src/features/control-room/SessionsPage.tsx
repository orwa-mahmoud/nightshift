import { NAMESPACES } from "@core/constants";
import { Stack } from "@mantine/core";
import { PageHeading } from "@shared/ui/PageActions";
import { useMemo } from "react";
import { useTranslation } from "react-i18next";
import { CONTROL_ROOM_PAGE_PATHS } from "@shared/control-room-paths";
import { SessionsList } from "./storage/SessionsList";

/** Every session the agents keep on the disk, as a list. */
export const SessionsPage = () => {
  const { t } = useTranslation(NAMESPACES.controlRoom);
  const trail = useMemo(() => [{ label: t("title"), to: CONTROL_ROOM_PAGE_PATHS.all }], [t]);
  return (
    <Stack gap="md">
      <PageHeading name={t("storage.title")} trail={trail} />
      <SessionsList />
    </Stack>
  );
};
