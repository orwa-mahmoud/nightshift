import { ACTION_KINDS } from "@contracts/catalog";
import { STORAGE_COLOURS, STORAGE_STANDING, STORAGE_STATES, type BuildCleared, type LeftWorktree, type ProjectStorage, type StorageTree } from "@contracts/health";
import { NAMESPACES, QUERY_KEYS } from "@core/constants";
import { Alert, Anchor, Badge, Button, Group, Stack, Text } from "@mantine/core";
import { enumOf, projectIdField, requiredTextArgument } from "@shared/catalog/arguments";
import { useAction } from "@shared/catalog/context";
import { useClick } from "@shared/catalog/use-click";
import { useFormat } from "@shared/format";
import { projectTabPath } from "@shared/project-tabs";
import { ConfirmDialog } from "@shared/ui/ConfirmButton";
import { QueryState } from "@shared/ui/QueryState";
import { Section } from "@shared/ui/Section";
import { StateView } from "@shared/ui/StateView";
import { IconArchive, IconEraser, IconTrash } from "@tabler/icons-react";
import { useQueryClient } from "@tanstack/react-query";
import { type ReactNode, useState } from "react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";
import { useProjectStorage } from "@shared/projects/use-project-storage";
import { isRemovable, useLeftWorktrees } from "@shared/worktrees/api";
import { REMOVE_WORKTREE_KEY, removalOf } from "@shared/worktrees/use-remove-worktree";
import { WhatWouldGo } from "@shared/worktrees/WorktreeList";
import { clearBuild } from "./api";
import { ListRow, WrappedPath } from "@shared/ui/listed";

const CLEAR_KEY = "health.clear-build";

const COLOUR_OF = {
  [STORAGE_COLOURS.none]: "gray",
  [STORAGE_COLOURS.warn]: "yellow",
  [STORAGE_COLOURS.alert]: "red",
} as const;

/** A worktree has a row of its own from this part of the whole on; smaller ones clear nothing worth a look. */
const LARGE_PART = 0.05;

/** The colour in words, never colour alone. */
const ColourWords = ({ storage }: Readonly<{ storage: ProjectStorage }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  if (storage.colour === STORAGE_COLOURS.none) return <Text size="sm">{t("storage.under")}</Text>;
  return (
    <Badge color={COLOUR_OF[storage.colour]} variant="light" tt="none">
      {t(`storage.colour.${storage.colour}`)}
    </Badge>
  );
};

/** The total with its colour, when it was measured, and the four parts it is made of. */
const Figures = ({ storage, bytes }: Readonly<{ storage: ProjectStorage; bytes: number }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  const format = useFormat();
  const { parts } = storage;
  return (
    <>
      <Group gap="sm">
        <Text fw={600} data-testid="storage-total">{format.bytes(bytes)}</Text>
        <ColourWords storage={storage} />
        {storage.at !== null && <Text size="sm" c="dimmed">{t("storage.measured", { when: format.dateTime(new Date(storage.at).toISOString()) })}</Text>}
        {storage.due && <Text size="sm" c="dimmed" role="status">{t("storage.again")}</Text>}
      </Group>
      {parts !== null && (
        <Stack gap={4} data-testid="storage-parts">
          <Text size="sm">{t("storage.parts.worktrees", { size: format.bytes(parts.worktrees) })}</Text>
          <Text size="sm">{t("storage.parts.build", { size: format.bytes(parts.build) })}</Text>
          <Text size="sm">{t("storage.parts.logs", { size: format.bytes(parts.logs) })}</Text>
          <Text size="sm">{t("storage.parts.records", { size: format.bytes(parts.records) })}</Text>
        </Stack>
      )}
    </>
  );
};

/** Whether what a build makes again in this worktree can be cleared: there is some, and no shift works in it. */
const isClearable = (tree: StorageTree): boolean => tree.build > 0 && tree.standing !== STORAGE_STANDING.atWork;

/** One worktree that holds much: what it is, what clears it, and the buttons that do. */
const TreeRow = ({ tree, removable, archivable, busy, onArchive, onClear, onRemove }: Readonly<{
  tree: StorageTree;
  /** The worktree as it can be removed; undefined when it cannot. */
  removable: LeftWorktree | undefined;
  archivable: boolean;
  busy: boolean;
  onArchive: () => void;
  onClear: () => void;
  onRemove: (worktree: LeftWorktree) => void;
}>) => {
  const { t } = useTranslation(NAMESPACES.health);
  const format = useFormat();
  const tip = (() => {
    if (tree.standing === STORAGE_STANDING.archived) {
      if (removable === undefined) return null;
      return removable.stays === null ? t("storage.removeTip") : t(`worktrees.stays.${removable.stays}`);
    }
    if (tree.standing === STORAGE_STANDING.finished) return archivable ? t("storage.archiveTip") : null;
    return t(`storage.${tree.standing}`);
  })();
  return (
    <ListRow testId="storage-tree">
      <Stack gap="xs">
        <Stack gap={2} style={{ minWidth: 0 }}>
          <Text size="sm" fw={500} style={{ overflowWrap: "anywhere" }}>{t("storage.tree", { shift: tree.shift, size: format.bytes(tree.bytes) })}</Text>
          <WrappedPath path={tree.path} />
          {isClearable(tree) && <Text size="sm" c="dimmed">{t("storage.clearTip", { size: format.bytes(tree.build) })}</Text>}
          {tip !== null && <Text size="sm" c="dimmed">{tip}</Text>}
        </Stack>
        <Group gap="xs">
          {isClearable(tree) && (
            <Button size="compact-sm" variant="light" leftSection={<IconEraser size={14} />} loading={busy} onClick={onClear}>
              {t("storage.clear")}
            </Button>
          )}
          {archivable && (
            <Button size="compact-sm" variant="light" leftSection={<IconArchive size={14} />} onClick={onArchive}>
              {t("storage.archive")}
            </Button>
          )}
          {removable !== undefined && (
            <Button size="compact-sm" variant="light" color="red" leftSection={<IconTrash size={14} />} onClick={() => { onRemove(removable); }}>
              {t("worktrees.remove")}
            </Button>
          )}
        </Group>
      </Stack>
    </ListRow>
  );
};

const Paths = ({ title, paths }: Readonly<{ title: string; paths: readonly string[] }>) =>
  paths.length === 0 ? null : (
    <Stack gap={2}>
      <Text size="sm">{title}</Text>
      {paths.map((path) => <WrappedPath key={path} path={path} />)}
    </Stack>
  );

/** What a clear did: the room it gave back, what stayed, and why nothing went when nothing did. */
const ClearedView = ({ done }: Readonly<{ done: BuildCleared }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  const format = useFormat();
  return (
    <Alert color={done.stays === null && done.failed.length === 0 ? "teal" : "orange"} variant="light" role="status" data-testid="build-cleared">
      {done.stays === null ? (
        <Stack gap="xs">
          <Text size="sm">{t("storage.cleared", { size: format.bytes(done.bytes) })}</Text>
          <Paths title={t("storage.stayed")} paths={done.kept} />
          <Paths title={t("storage.failed")} paths={done.failed} />
        </Stack>
      ) : (
        <Text size="sm">{t("storage.nothing")} {t(`worktrees.stays.${done.stays}`)}</Text>
      )}
    </Alert>
  );
};

type Asking = Readonly<{ what: "clear"; tree: StorageTree }> | Readonly<{ what: "remove"; worktree: LeftWorktree }>;

/** What archives a shift of the project, joined in by the page: whether one can be archived, and asking about it. */
export interface Archiving {
  readonly can: (shiftId: string) => boolean;
  readonly ask: (shiftId: string) => void;
}
export type WithArchiving = (props: Readonly<{ projectId: string; children: (archiving: Archiving) => ReactNode }>) => ReactNode;

/** How much room the project's Nightshift folder takes, its parts, and what clears a large one. */
export const Storage = ({ projectId, archiving }: Readonly<{ projectId: string; archiving: Archiving }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  const format = useFormat();
  const queryClient = useQueryClient();
  const read = useProjectStorage(projectId);
  const left = useLeftWorktrees(projectId);
  const { click, busy, error } = useClick();
  const [asking, setAsking] = useState<Asking | null>(null);
  const [cleared, setCleared] = useState<BuildCleared | null>(null);
  const storage = read.data;
  const trees = storage?.trees ?? [];
  const large = trees.filter((tree) => tree.bytes >= (storage?.bytes ?? 0) * LARGE_PART).sort((a, b) => b.bytes - a.bytes);
  const clearable = trees.filter(isClearable).map((tree) => tree.path);
  const removable = new Map((left.data?.worktrees ?? []).filter(isRemovable).map((worktree) => [worktree.path, worktree]));
  const measureAgain = () => queryClient.invalidateQueries({ queryKey: QUERY_KEYS.projectStorage(projectId) });

  useAction(
    () => ({
      descriptor: {
        key: CLEAR_KEY,
        kind: ACTION_KINDS.destructive,
        description: "Clear the build output of one worktree of the project: only what a build or an install makes again. The worktree, its branch, its changes, and every report, result and piece of evidence stay. Nothing goes while its shift is at work or a program is in it.",
        projectArgument: "projectId",
        arguments: { type: "object", properties: { projectId: projectIdField(projectId), path: { type: "string", enum: enumOf(clearable), description: "The worktree's folder." } }, required: ["projectId", "path"], additionalProperties: false },
      },
      isAvailable: () => clearable.length > 0,
      run: async (args) => {
        setCleared(null);
        const done = await clearBuild(projectId, requiredTextArgument(args, "path"));
        setCleared(done);
        await measureAgain();
        return done;
      },
    }),
    [projectId, clearable.join("|"), queryClient],
  );

  const confirmed = () => {
    if (asking === null) return;
    setAsking(null);
    if (asking.what === "clear") void click(CLEAR_KEY, { projectId, path: asking.tree.path }).then(() => measureAgain());
    else void click(REMOVE_WORKTREE_KEY, removalOf(projectId, asking.worktree)).then(() => measureAgain());
  };
  return (
    <div id="storage">
      <Section title={t("storage.title")}>
        <Stack gap="sm" data-testid="storage">
          <Text size="sm" c="dimmed">{t("storage.about")}</Text>
          {error !== null && <StateView state={{ kind: "failed", message: error }} />}
          {cleared !== null && <ClearedView done={cleared} />}
          <QueryState isPending={read.isPending} error={read.error} hasData={storage !== undefined} onRetry={() => void read.refetch()}>
            {storage?.state === STORAGE_STATES.failed && <Alert color="orange" variant="light" role="status">{t("storage.unread")}</Alert>}
            {storage?.state === STORAGE_STATES.unmeasured && <Text size="sm" role="status">{t("storage.measuring")}</Text>}
            {storage?.state === STORAGE_STATES.measured && storage.bytes !== null && (
              <Stack gap="sm">
                <Figures storage={storage} bytes={storage.bytes} />
                {storage.parts !== null && storage.parts.logs > 0 && (
                  <Text size="sm" c="dimmed">
                    {t("storage.logsTip")}{" "}
                    <Anchor component={Link} to={projectTabPath(projectId, "archive")} inherit>{t("storage.logsLink")}</Anchor>
                  </Text>
                )}
                {large.map((tree) => (
                  <TreeRow
                    key={tree.path}
                    tree={tree}
                    removable={tree.standing === STORAGE_STANDING.archived ? removable.get(tree.path) : undefined}
                    archivable={tree.standing === STORAGE_STANDING.finished && tree.shiftId !== null && archiving.can(tree.shiftId)}
                    busy={busy === CLEAR_KEY}
                    onArchive={() => { if (tree.shiftId !== null) archiving.ask(tree.shiftId); }}
                    onClear={() => { setAsking({ what: "clear", tree }); }}
                    onRemove={(worktree) => { setAsking({ what: "remove", worktree }); }}
                  />
                ))}
              </Stack>
            )}
          </QueryState>
        </Stack>
      </Section>
      <ConfirmDialog
        opened={asking !== null}
        title={asking?.what === "clear" ? t("storage.confirm") : t("worktrees.confirm")}
        body={
          asking?.what === "remove" ? (
            <WhatWouldGo projectId={projectId} worktree={asking.worktree} />
          ) : (
            asking !== null && (
              <Stack gap="xs">
                <WrappedPath path={asking.tree.path} />
                <Text size="sm">{t("storage.confirmBody", { size: format.bytes(asking.tree.build) })}</Text>
              </Stack>
            )
          )
        }
        action={asking?.what === "clear" ? t("storage.clear") : t("worktrees.remove")}
        onClose={() => { setAsking(null); }}
        onConfirm={confirmed}
      />
    </div>
  );
};
