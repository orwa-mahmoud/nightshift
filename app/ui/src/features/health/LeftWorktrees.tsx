import { ACTION_KINDS } from "@contracts/catalog";
import type { LeftWorktree, WorktreeRemoval } from "@contracts/health";
import { NAMESPACES, QUERY_KEYS } from "@core/constants";
import { leftToRight } from "@core/direction";
import { Alert, Button, Code, Group, Stack, Text } from "@mantine/core";
import { enumOf, projectIdField, requiredTextArgument } from "@shared/catalog/arguments";
import { useAction } from "@shared/catalog/context";
import { useClick } from "@shared/catalog/use-click";
import { useListFocus } from "@shared/hooks/use-list-focus";
import { useFormat } from "@shared/format";
import { ConfirmDialog } from "@shared/ui/ConfirmButton";
import { QueryState } from "@shared/ui/QueryState";
import { Section } from "@shared/ui/Section";
import { StateView } from "@shared/ui/StateView";
import { IconTrash } from "@tabler/icons-react";
import { useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { removeWorktree, useLeftWorktrees } from "./api";
import { PathText, Row } from "./parts";
import { takeAnswer } from "@shared/api/take-answer";

const REMOVE_KEY = "health.remove-worktree";
/** How many of the files a worktree stays for are named. */
const NAMED = 5;

/** Which worktree it is: its folder, the shift it was made for and its branch. */
const WhichWorktree = ({ worktree, where }: Readonly<{ worktree: LeftWorktree; where: (path: string) => string }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  return (
    <>
      <PathText path={where(worktree.path)} />
      <Text size="sm" component="div" style={{ overflowWrap: "anywhere" }}>
        <bdi>{worktree.shift}</bdi> · {t("maintenance.branch")}: <Code dir="ltr">{worktree.branch}</Code>
      </Text>
    </>
  );
};

/** One worktree: the shift it was made for, and its Remove, or why it stays. */
const Worktree = ({ worktree, where, removing, onRemove }: Readonly<{ worktree: LeftWorktree; where: (path: string) => string; removing: boolean; onRemove: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  const format = useFormat();
  const more = worktree.files.length - NAMED;
  return (
    <Row testId="left-worktree">
      <Group justify="space-between" wrap="nowrap" align="flex-start">
        <Stack gap={2} style={{ minWidth: 0 }}>
          <WhichWorktree worktree={worktree} where={where} />
          {worktree.stays !== null && <Text size="xs" c="dimmed">{t(`worktrees.stays.${worktree.stays}`)}</Text>}
          {worktree.files.slice(0, NAMED).map((file) => <PathText key={file} path={file} />)}
          {more > 0 && <Text size="xs" c="dimmed">{t("worktrees.more", { number: format.number(more) })}</Text>}
        </Stack>
        {worktree.stays === null && (
          <Button size="compact-sm" variant="light" color="red" style={{ flex: "none" }} leftSection={<IconTrash size={14} />} loading={removing} onClick={onRemove}>
            {t("worktrees.remove")}
          </Button>
        )}
      </Group>
    </Row>
  );
};

/** The worktrees the project's shifts left: Remove on each one whose work is merged, and why every other one stays. */
export const LeftWorktrees = ({ projectId, where }: Readonly<{ projectId: string; where: (path: string) => string }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  const queryClient = useQueryClient();
  const read = useLeftWorktrees(projectId);
  const { click, busy, error } = useClick();
  const { list, askFocus } = useListFocus(busy !== null);
  const [asked, setAsked] = useState<string | null>(null);
  const [removing, setRemoving] = useState<string | null>(null);
  const [kept, setKept] = useState<WorktreeRemoval | null>(null);
  const [gone, setGone] = useState<LeftWorktree | null>(null);
  const all = read.data?.worktrees ?? [];
  const asking = all.find((worktree) => worktree.path === asked);
  const removable = all.filter((worktree) => worktree.stays === null).map((worktree) => worktree.path);
  useAction(
    () => ({
      descriptor: {
        key: REMOVE_KEY,
        kind: ACTION_KINDS.destructive,
        description: "Remove a leftover worktree whose work is merged. Its branch and commits stay. Everything is looked at again first, and one that holds anything not merged or not committed stays.",
        projectArgument: "projectId",
        arguments: { type: "object", properties: { projectId: projectIdField(projectId), path: { type: "string", enum: enumOf(removable), description: "The worktree's folder." } }, required: ["projectId", "path"], additionalProperties: false },
      },
      isAvailable: () => removable.length > 0,
      run: async (args) => {
        const path = requiredTextArgument(args, "path");
        const done = await removeWorktree(projectId, path);
        takeAnswer(queryClient, QUERY_KEYS.leftWorktrees(projectId), { worktrees: done.worktrees });
        setKept(done.removed ? null : done);
        setGone(done.removed ? (all.find((worktree) => worktree.path === path) ?? null) : null);
        return done;
      },
    }),
    [projectId, removable.join("|"), queryClient],
  );
  return (
    <Section title={t("worktrees.title")}>
      <Stack ref={list} tabIndex={-1} gap="sm" data-testid="left-worktrees">
        <Text size="sm" c="dimmed">{t("worktrees.about")}</Text>
        {error !== null && <StateView state={{ kind: "failed", message: error }} />}
        {gone !== null && (
          <Alert color="teal" variant="light" role="status" data-testid="worktree-removed">
            <Text size="sm" style={{ overflowWrap: "anywhere" }}>{t("worktrees.removed", { folder: leftToRight(where(gone.path)), branch: leftToRight(gone.branch) })}</Text>
          </Alert>
        )}
        {kept !== null && (
          <Alert color="orange" variant="light" role="status">
            <Text size="sm">{t("worktrees.kept")}</Text>
            <Code block dir="ltr" mt="xs">{kept.said}</Code>
          </Alert>
        )}
        <QueryState isPending={read.isPending} error={read.error} hasData={read.data !== undefined} onRetry={() => void read.refetch()}>
          {all.length === 0 ? (
            <Text size="sm" c="dimmed">{t("worktrees.none")}</Text>
          ) : (
            all.map((worktree) => <Worktree key={worktree.path} worktree={worktree} where={where} removing={busy !== null && removing === worktree.path} onRemove={() => { setAsked(worktree.path); }} />)
          )}
        </QueryState>
      </Stack>
      <ConfirmDialog
        opened={asked !== null}
        title={t("worktrees.confirm")}
        body={
          <Stack gap="xs">
            {asking !== undefined && <WhichWorktree worktree={asking} where={where} />}
            <Text size="sm">{t("worktrees.confirmBody")}</Text>
          </Stack>
        }
        action={t("worktrees.remove")}
        onClose={() => { setAsked(null); }}
        onConfirm={() => { setRemoving(asked); setKept(null); setGone(null); askFocus(); void click(REMOVE_KEY, { projectId, path: asked ?? "" }); }}
      />
    </Section>
  );
};
