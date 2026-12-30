import { NAMESPACES } from "@core/constants";
import { Stack, Text } from "@mantine/core";
import { Fold } from "@shared/ui/parts";
import { QueryState } from "@shared/ui/QueryState";
import { useLeftWorktrees } from "@shared/worktrees/api";
import { WorktreeList } from "@shared/worktrees/WorktreeList";
import { useTranslation } from "react-i18next";

/** Every worktree the project's shifts left, one press away: why each stays, what runs from it, the room it takes, and Remove on each one that can go. */
export const LeftWorktrees = ({ projectId }: Readonly<{ projectId: string }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  const read = useLeftWorktrees(projectId);
  const all = read.data?.worktrees ?? [];
  return (
    <div data-testid="left-worktrees">
      <QueryState isPending={read.isPending} error={read.error} hasData={read.data !== undefined} onRetry={() => void read.refetch()}>
        {all.length > 0 && (
          <Fold title={t("worktrees.all", { count: all.length })}>
            <Stack gap="sm">
              <Text size="sm" c="dimmed">{t("worktrees.about")}</Text>
              <WorktreeList projectId={projectId} worktrees={all} />
            </Stack>
          </Fold>
        )}
      </QueryState>
    </div>
  );
};
