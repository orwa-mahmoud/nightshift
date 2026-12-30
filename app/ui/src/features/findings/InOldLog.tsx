import { NAMESPACES, QUERY_KEYS } from "@core/constants";
import { Alert, Stack, Text } from "@mantine/core";
import { useProjectNames } from "@shared/project-names";
import { MigrateRecords } from "@shared/projects/MigrateRecords";
import { useQueryClient } from "@tanstack/react-query";
import { useCallback } from "react";
import { useTranslation } from "react-i18next";

/** That some findings are still lines of a shared log, and the button that gives each a file of its own. */
export const InOldLog = ({ projectId }: Readonly<{ projectId: string }>) => {
  const { t } = useTranslation(NAMESPACES.findings);
  const client = useQueryClient();
  const name = useProjectNames().get(projectId) ?? "";
  const refresh = useCallback(() => Promise.all([QUERY_KEYS.findings(projectId), QUERY_KEYS.shifts(projectId)].map((queryKey) => client.invalidateQueries({ queryKey }))), [client, projectId]);
  return (
    <Alert color="blue" variant="light" data-testid="findings-in-old-log">
      <Stack gap="xs" align="flex-start">
        <Text size="sm">{t("listed")}</Text>
        <MigrateRecords project={{ id: projectId, name }} description={`Give each finding in the snag logs of ${name}, archived shifts included, a file of its own. It closes none. Refused while a shift is at work in the project: that shift has to be stopped first.`} onDone={refresh} />
      </Stack>
    </Alert>
  );
};
