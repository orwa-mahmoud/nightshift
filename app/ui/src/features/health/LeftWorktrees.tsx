import { NAMESPACES } from "@core/constants";
import { Stack, Text } from "@mantine/core";
import { QueryState } from "@shared/ui/QueryState";
import { Section } from "@shared/ui/Section";
import { useLeftWorktrees } from "@shared/worktrees/api";
import { WorktreeList } from "@shared/worktrees/WorktreeList";
import { useTranslation } from "react-i18next";

/** The worktrees the project's shifts left: why each stays, the room it takes, and Remove on each one that can go. */
export const LeftWorktrees = ({ projectId }: Readonly<{ projectId: string }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  const read = useLeftWorktrees(projectId);
  const all = read.data?.worktrees ?? [];
  return (
    <Section title={t("worktrees.title")}>
      <Stack gap="sm" data-testid="left-worktrees">
        <Text size="sm" c="dimmed">{t("worktrees.about")}</Text>
        <QueryState isPending={read.isPending} error={read.error} hasData={read.data !== undefined} onRetry={() => void read.refetch()}>
          {all.length === 0 && <Text size="sm" c="dimmed">{t("worktrees.none")}</Text>}
          <WorktreeList projectId={projectId} worktrees={all} />
        </QueryState>
      </Stack>
    </Section>
  );
};
