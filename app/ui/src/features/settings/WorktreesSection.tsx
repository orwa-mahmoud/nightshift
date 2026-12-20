import { NAMESPACES } from "@core/constants";
import { Button, Group, Switch, Text } from "@mantine/core";
import { errorCodeOf } from "@shared/api/client";
import { useSetWorktreeSettings, useWorktreeSettings } from "@shared/settings/worktrees";
import { QueryState } from "@shared/ui/QueryState";
import { useTranslation } from "react-i18next";
import { ProjectSettings } from "./ProjectSettings";
import { SettingRow } from "./SettingRow";

/** The switch of one project or one shift, saved as soon as it is turned. */
const RemoveMerged = ({ projectId, shiftId }: Readonly<{ projectId: string; shiftId: string | null }>) => {
  const { t } = useTranslation(NAMESPACES.settings);
  const { t: tCommon } = useTranslation();
  const settings = useWorktreeSettings(projectId, shiftId);
  const change = useSetWorktreeSettings(projectId, shiftId);
  const current = settings.data?.autoRemoveMerged;
  const sourceSaid = current === undefined ? "" : t(`askOwner.source.${current.source}`);
  const from = shiftId === null || current === undefined ? "" : ` ${sourceSaid}`;

  return (
    <QueryState isPending={settings.isPending} error={settings.error} hasData={current !== undefined} onRetry={() => void settings.refetch()}>
      {current !== undefined && (
        <div data-testid="worktree-rows" data-scope={shiftId ?? "project"}>
          <SettingRow label={t("worktrees.autoRemoveMerged.label")} hint={`${t("worktrees.autoRemoveMerged.hint")}${from}`}>
            {(labelId) => (
              <Group gap="xs">
                <Switch aria-labelledby={labelId} checked={current.value} disabled={change.isPending} onChange={(event) => { change.mutate({ autoRemoveMerged: event.currentTarget.checked }); }} />
                {shiftId !== null && current.source === "shift" && (
                  <Button size="compact-xs" variant="subtle" onClick={() => { change.mutate({ autoRemoveMerged: null }); }}>
                    {t("askOwner.useProject")}
                  </Button>
                )}
              </Group>
            )}
          </SettingRow>
          {change.error !== null && (
            <Text size="sm" c="red" role="alert">
              {tCommon(`errors.${errorCodeOf(change.error)}`)}
            </Text>
          )}
        </div>
      )}
    </QueryState>
  );
};

/** Whether a Builder's worktree goes by itself once its work is merged: for a project, and for each of its shifts that is not filed. */
export const WorktreesSection = () => {
  const { t } = useTranslation(NAMESPACES.settings);
  return (
    <ProjectSettings title={t("worktrees.title")} noProject={t("worktrees.noProject")}>
      {(projectId, shiftId) => <RemoveMerged projectId={projectId} shiftId={shiftId} />}
    </ProjectSettings>
  );
};
