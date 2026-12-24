import { useShown } from "@shared/hooks/use-shown";
import type { ProjectSummary } from "@contracts/projects";
import { NAMESPACES, QUERY_KEYS } from "@core/constants";
import { Stack, Text } from "@mantine/core";
import { projectTabPath } from "@shared/project-tabs";
import { useQueryClient } from "@tanstack/react-query";
import { useCallback } from "react";
import { useTranslation } from "react-i18next";
import { useNavigate } from "react-router";
import { MigrateRecords } from "./MigrateRecords";

/** Why nothing of an older project shows, and the button that brings it here: it says what changes, migrates it and opens it. */
export const OlderProject = ({ project }: Readonly<{ project: ProjectSummary }>) => {
  const { t } = useTranslation(NAMESPACES.projects);
  const queryClient = useQueryClient();
  const navigate = useNavigate();
  const isShown = useShown();
  const open = useCallback(async () => {
    // Once the project is read again this part is gone with its page still open, so it asks first.
    const waits = isShown();
    await queryClient.invalidateQueries({ queryKey: QUERY_KEYS.projects });
    if (waits) await navigate(projectTabPath(project.id, "shifts"));
  }, [queryClient, navigate, isShown, project.id]);
  return (
    <Stack gap="xs" align="flex-start" data-testid="older-project" onClick={(event) => { event.stopPropagation(); }}>
      <Text size="sm">{t("older")}</Text>
      <MigrateRecords project={project} description={`Migrate the project ${project.name}, which an earlier version of Nightshift set up, to the current one, and open it. Refused while a shift is at work in it: that shift has to be stopped first.`} onDone={open} />
    </Stack>
  );
};
