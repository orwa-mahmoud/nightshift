import { NAMESPACES } from "@core/constants";
import { Stack, Text } from "@mantine/core";
import { MigrateRecords } from "@shared/projects/MigrateRecords";
import { useQueryClient } from "@tanstack/react-query";
import { useCallback } from "react";
import { useTranslation } from "react-i18next";
import type { ProjectDecision } from "./answer";
import { refreshDecisions } from "./refresh";

/** Why a decision in the list of a filed shift takes no answer yet, and the button that gives every one of the project a file. */
export const InOldList = ({ decision: { projectId, projectName } }: Readonly<{ decision: ProjectDecision }>) => {
  const { t } = useTranslation(NAMESPACES.decisions);
  const client = useQueryClient();
  const refresh = useCallback(() => refreshDecisions(client, projectId), [client, projectId]);
  return (
    <Stack gap="xs" align="flex-start" data-testid="decision-in-old-list">
      <Text size="sm">{t("listed")}</Text>
      <MigrateRecords project={{ id: projectId, name: projectName }} description={`Give each decision in the lists of the archived shifts of ${projectName} a file of its own, so it can be answered. It answers none. Refused while a shift is at work in the project: that shift has to be stopped first.`} onDone={refresh} />
    </Stack>
  );
};
