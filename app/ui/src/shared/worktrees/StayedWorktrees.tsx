import type { LeftWorktree } from "@contracts/health";
import { NAMESPACES } from "@core/constants";
import { Stack, Text } from "@mantine/core";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Section } from "../ui/Section";
import { StateView } from "../ui/StateView";
import { useLeftWorktrees } from "./api";
import { WorktreeList } from "./WorktreeList";

const NONE: readonly LeftWorktree[] = [];

/** The worktrees that stayed after the shifts `shiftIds` were archived. Nothing when none did. */
export const StayedWorktrees = ({ projectId, shiftIds }: Readonly<{ projectId: string; shiftIds: readonly string[] }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  const { data, error } = useLeftWorktrees(projectId, shiftIds.length > 0);
  const stayed = (data?.worktrees ?? NONE).filter(({ archived, shiftId }) => archived && shiftId !== null && shiftIds.includes(shiftId));
  // Once some were listed, the section stays, so that it can say the last one went.
  const [listed, setListed] = useState(false);
  if (stayed.length > 0 && !listed) setListed(true);
  if (shiftIds.length === 0 || (stayed.length === 0 && !listed && error === null)) return null;
  return (
    <Section title={t("worktrees.stayed")}>
      <Stack gap="sm" data-testid="stayed-worktrees">
        {error !== null && data === undefined ? (
          <StateView state={{ kind: "failed", message: t("worktrees.unread") }} />
        ) : (
          <>
            {stayed.length > 0 && <Text size="sm" c="dimmed">{t("worktrees.stayedAbout")}</Text>}
            <WorktreeList projectId={projectId} worktrees={stayed} />
          </>
        )}
      </Stack>
    </Section>
  );
};
