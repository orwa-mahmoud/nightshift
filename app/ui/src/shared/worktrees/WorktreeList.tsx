import type { LeftWorktree, Running, WorktreeStays } from "@contracts/health";
import { NAMESPACES } from "@core/constants";
import { leftToRight } from "@core/direction";
import { Alert, Button, Code, Divider, Group, Stack, Text } from "@mantine/core";
import { IconTrash } from "@tabler/icons-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { useClicksOn } from "../catalog/use-clicks-on";
import { useFormat } from "../format";
import { pathInProject } from "../projects/path-in-project";
import { projectById, useProjects } from "../projects/use-projects";
import { ConfirmDialog } from "../ui/ConfirmButton";
import { Folded } from "../ui/Folded";
import { ListRow, WrappedPath } from "../ui/listed";
import { StateView } from "../ui/StateView";
import { isRemovable } from "./api";
import { useRunning } from "./running";
import { RunningPrograms } from "./RunningPrograms";
import { type Ended, REMOVE_WORKTREE_KEY, removalOf, useRemoveWorktree } from "./use-remove-worktree";

/** How many of the files a worktree stays for are named. */
const NAMED = 5;

/** The reason that what runs from the worktree says better. */
const IN_USE: WorktreeStays = "inUse";

/** How the project names a path of it. */
const useWhere = (projectId: string) => {
  const projectPath = projectById(useProjects().data, projectId)?.path ?? null;
  return (path: string) => pathInProject(projectPath, path);
};

/** Which worktree it is: its folder, the shift it was made for, its branch and the room it takes. */
const WhichWorktree = ({ projectId, worktree }: Readonly<{ projectId: string; worktree: LeftWorktree }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  const format = useFormat();
  const where = useWhere(projectId);
  return (
    <>
      <WrappedPath path={where(worktree.path)} />
      <Text size="sm" component="div" style={{ overflowWrap: "anywhere" }}>
        <bdi>{worktree.shift}</bdi> · {t("maintenance.branch")}: <Code dir="ltr">{worktree.branch}</Code>
        {worktree.bytes !== null && <> · {format.bytes(worktree.bytes)}</>}
      </Text>
    </>
  );
};

/** What the question before a removal says: the worktree, every file that would be lost with it, and what stays. */
export const WhatWouldGo = ({ projectId, worktree }: Readonly<{ projectId: string; worktree: LeftWorktree }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  const { loss, stays } = worktree;
  return (
    <Stack gap="xs">
      <WhichWorktree projectId={projectId} worktree={worktree} />
      {loss !== null && stays !== null && <Text size="sm">{t(`worktrees.stays.${stays}`)}</Text>}
      {loss !== null && (
        <Stack gap={2} data-testid="worktree-loss">
          <Text size="sm" fw={600}>{t(loss.files.length === 0 ? "worktrees.losesNothing" : "worktrees.loses")}</Text>
          <Folded items={loss.files}>{(file) => <WrappedPath key={file} path={file} />}</Folded>
        </Stack>
      )}
      <Text size="sm">{t(loss === null ? "worktrees.confirmBody" : "worktrees.confirmLoss")}</Text>
    </Stack>
  );
};

/** One worktree: the shift it was made for, what runs from it, why it stays, and its Remove when it can go. */
const Worktree = ({ projectId, worktree, running, looking, removing, error, onRemove }: Readonly<{ projectId: string; worktree: LeftWorktree; running: readonly Running[]; /** What runs is not read yet. */ looking: boolean; removing: boolean; /** Why removing it did not work. */ error: string | null; onRemove: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  const format = useFormat();
  const more = worktree.files.length - NAMED;
  const saidByWhatRuns = worktree.stays === IN_USE && (looking || running.length > 0);
  return (
    <ListRow testId="left-worktree">
      <Group justify="space-between" wrap="nowrap" align="flex-start">
        <Stack gap={2} style={{ minWidth: 0 }}>
          <WhichWorktree projectId={projectId} worktree={worktree} />
          {worktree.stays !== null && !saidByWhatRuns && <Text size="xs" c="dimmed">{t(`worktrees.stays.${worktree.stays}`)}</Text>}
          {worktree.files.slice(0, NAMED).map((file) => <WrappedPath key={file} path={file} />)}
          {more > 0 && <Text size="xs" c="dimmed">{t("worktrees.more", { number: format.number(more) })}</Text>}
        </Stack>
        {isRemovable(worktree) && (
          <Button size="compact-sm" variant="light" color="red" style={{ flex: "none" }} leftSection={<IconTrash size={14} />} loading={removing} onClick={onRemove}>
            {t("worktrees.remove")}
          </Button>
        )}
      </Group>
      {error !== null && <StateView state={{ kind: "failed", message: error }} />}
      {/* An agent of a shift that is not archived may still use it. */}
      {running.length > 0 && (
        <Stack gap="xs" mt={6}>
          <Divider />
          <RunningPrograms projectId={projectId} running={running} asksFirst={!worktree.archived} />
        </Stack>
      )}
    </ListRow>
  );
};

/** How the last removal ended. */
const HowItEnded = ({ projectId, ended }: Readonly<{ projectId: string; ended: Ended }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  const where = useWhere(projectId);
  if ("gone" in ended) {
    return (
      <Alert color="teal" variant="light" role="status" data-testid="worktree-removed">
        <Text size="sm" style={{ overflowWrap: "anywhere" }}>{t("worktrees.removed", { folder: leftToRight(where(ended.gone.path)), branch: leftToRight(ended.gone.branch) })}</Text>
      </Alert>
    );
  }
  return (
    <Alert color="orange" variant="light" role="status">
      <Text size="sm">{t("worktrees.kept")}</Text>
      <Code block dir="ltr" mt="xs">{ended.kept.said}</Code>
    </Alert>
  );
};

/** Worktrees with why each stays, the room it takes and its Remove, which first names what would be lost. */
export const WorktreeList = ({ projectId, worktrees }: Readonly<{ projectId: string; worktrees: readonly LeftWorktree[] }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  const { click, of } = useClicksOn(`worktrees:${projectId}`, `worktrees:${projectId}`);
  const { data, isLoading: looking } = useRunning(projectId, worktrees.length > 0);
  const running = data?.running ?? [];
  const { ended, forget } = useRemoveWorktree(projectId, worktrees);
  /** The worktree the question is about, as the person was shown it, kept while the question closes. */
  const [asked, setAsked] = useState<LeftWorktree | null>(null);
  const [asking, setAsking] = useState(false);
  return (
    <>
      {ended !== null && <HowItEnded projectId={projectId} ended={ended} />}
      {worktrees.map((worktree) => (
        <Worktree key={worktree.path} projectId={projectId} worktree={worktree} running={running.filter((one) => one.worktree === worktree.path)} looking={looking} removing={of(worktree.path).busy === REMOVE_WORKTREE_KEY} error={of(worktree.path).error} onRemove={() => { setAsked(worktree); setAsking(true); }} />
      ))}
      <ConfirmDialog
        opened={asking}
        title={t("worktrees.confirm")}
        body={asked !== null && <WhatWouldGo projectId={projectId} worktree={asked} />}
        action={t("worktrees.remove")}
        onClose={() => { setAsking(false); }}
        onConfirm={() => { if (asked !== null) { forget(); void click(asked.path, REMOVE_WORKTREE_KEY, removalOf(projectId, asked)); } }}
      />
    </>
  );
};
